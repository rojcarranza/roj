#!/bin/sh
# Gives each case of R17.txt to the shipped program and prints what cases/R17.lean prints.
# Needs jq. A script stands in for jira-cli: it hands over the answer that the case wrote.
set -eu
work=$(mktemp -d "${TMPDIR:-/tmp}/r17.XXXXXX")
trap 'rm -rf "$work"' EXIT
# The program is this case's own copy, for the reason given in cases/R12.sh.
shared=${CARGO_BUILD_BUILD_DIR:-${CARGO_TARGET_DIR:-$PWD/target}}
CARGO_BUILD_BUILD_DIR=$shared CARGO_TARGET_DIR=$work/build cargo build --quiet --locked -p roj --bin roj
roj=$work/build/debug/roj
unset ROJ_PROFILE XDG_CONFIG_HOME INFINITARY_AXI_KEY
export HOME="$work" ROJ_FORMAT=json GIT_TERMINAL_PROMPT=0 GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
need="plan the payroll export"
words="maple river stone"

echo '{"steps":[{"job":"ticket","tool":"jira"},{"job":"build"}]}' >"$work/plan"
mkdir -p "$work/bin" "$work/pack/review"
cat >"$work/bin/jira" <<'END'
#!/bin/sh
[ ! -s "$JIRA_SAYS.error" ] || { cat "$JIRA_SAYS.error" >&2; exit 1; }
cat "$JIRA_SAYS"
END
chmod +x "$work/bin/jira"
export PATH="$work/bin:$PATH"
printf -- '---\nname: review\ndescription: Use when the payroll export is reviewed\n---\n# review\n' >"$work/pack/review/SKILL.md"
(cd "$work/pack" && git init -q && git add . && git -c user.name=cases -c user.email=cases@example.com commit -qm pack)

# at <arguments>: one command in the case's project. Only `ledger new` reads the plan it is given.
at() { (cd "$home/app" && ROJ_HOME="$home/roj" JIRA_SAYS="$out.jira" "$roj" --profile work "$@" <"$work/plan" 2>>"$out.log"); }
must() { "$@" >"$out" || {
  cat "$out" "$out.log" >&2
  echo "could not prepare: $*" >&2; exit 1
}; }

# prepare <store>: a home with the ticket step of a planned run under way, whose id goes to a file.
prepare() {
  mkdir -p "$home/app"
  git init -q "$home/app"
  must at add "$work/pack" --yes --scope machine
  must at tool add jira --use "reads Jira tickets" --outside
  printf '\n[tickets]\ntool = "jira"\ncriteria = "customfield_1"\n' >>"$(find "$home/roj" -name roj.toml)"
  case $1 in
    project) printf '[memory]\nstore = "project"\n' >"$home/app/roj.toml" ;;
    sync)
      git init -q --bare -b main "$home/remote.git"
      must at setup --memory sync --remote "file://$home/remote.git" --yes
      ;;
  esac
  must at ledger new --need "$need" --kind feature
  jq -r .id "$out" >"$home/id"
  id=$(cat "$home/id")
  must at ledger approve "$id" --rev 1
  must at ledger approve "$id" --rev 1 --step 1
  must at ledger state "$id" --to running
  must at ledger step "$id" 1 --state running
}

# line <name> <journal>: the run's newest line, where the journal has one.
line() {
  [ -s "$2" ] || return 0
  jq -rsj --arg name "$1" '[.[] | select(.id == $ARGS.positional[0])] | select(. != []) | max_by(.seq)
    | " \($name)=\(.need)|\(if .skills == [] then "-" else .skills | join(",") end)|\([.tools[].count] | add // 0)"
      + "|\(.outcome)|\(.note // "-")"' "$2" --args "$id"
}

# ticket <key> <word>: a ticket as Jira gives it, with the word everywhere that text can stand.
ticket() {
  jq -n --arg key "$1" --arg w "$2" '{key: $key, self: "https://jira.example.com/rest/api/2/issue/\($w)", fields: {
    summary: "the \($w) title", description: "the \($w) text, see [the \($w) page|https://example.com/\($w)]",
    issuetype: {name: $w}, issueType: {name: $w}, status: {name: $w}, priority: {name: $w}, customfield_1: "the \($w) must work",
    parent: {key: "PAY-5", fields: {summary: "the \($w) parent"}},
    issuelinks: [{type: {outward: "blocks \($w)"}, outwardIssue: {key: "PAY-6", fields: {summary: "the \($w) link"}}}],
    comment: {total: 1, comments: [{id: "1", author: {displayName: $w}, created: $w, body: "the \($w) comment"}]}}}'
}

# step_keeps: the lines about Jira in the run's own file.
step_keeps() {
  find "$home/roj/data/ledgers" -name "*.md" -exec cat {} + | sed -n 's/^\(read\|sprint\): /&/p' |
    awk '{ printf "%s%s", (NR > 1 ? " + " : ""), $0 }'
}

# words_found: which of the three words are in any file of the home, or were ever pushed.
words_found() {
  find "$home/app" "$home/roj" -type f -exec cat {} + >"$out.files"
  cat "$out.files" "$out.pushed" | tr -d '\0' | tr -cs '[:lower:]' '\n' |
    grep -Ex "$(echo "$words" | tr ' ' '|')" | sort -u | paste -sd + -
}

# Reads the cases of one part and answers them. A ledger names its project's folder, so each case
# gets a copy of a prepared home in the one place it was prepared in.
part() {
  folder=$1 home=$1/home out=$1/out
  while read -r store commands; do
    rm -rf "$home"
    if [ ! -d "$folder/$store" ]; then
      prepare "$store"
      mv "$home" "$folder/$store"
    fi
    cp -R "$folder/$store" "$home"
    id=$(cat "$home/id")
    taken=""
    for command in $commands; do
      name=${command%%:*} rest=${command#*:}
      first=${rest%%:*} last=${rest#*:}
      : >"$out.jira"
      : >"$out.jira.error"
      case $name in
        read)
          ticket "$first" "$last" >"$out.jira"
          set -- ticket read "$first" --run "$id" --comments 9
          ;;
        fail)
          printf '\nError:\n  - the %s is not to be seen\n\njira: Received unexpected response '\''500'\''.\n' "$last" >"$out.jira.error"
          set -- ticket read "$first" --run "$id"
          ;;
        sprint)
          if [ "$rest" = - ]; then
            echo 'No result found for given query in project "PAY"' >"$out.jira.error"
          else
            for found in $(echo "$rest" | tr , ' '); do ticket "${found%%=*}" "${found#*=}"; done | jq -s . >"$out.jira"
          fi
          set -- ticket sprint --run "$id"
          ;;
        finish)
          set -- ledger step "$id" 1 --state "done"
          [ "$command" = finish ] || set -- "$@" --proof "the $rest title"
          ;;
        load) set -- load pack/review --run "$id" ;;
        done) set -- "done" --run "$id" --outcome partial --note "$rest" ;;
        sync) set -- sync ;;
        *)
          echo "not a command: $command" >&2; exit 1
          ;;
      esac
      if at "$@" >"$out.printed"; then
        taken="$taken+"
        # Without the text in what it printed, a read would show nothing about where the text goes.
        [ "$name" != read ] || grep -q "the $last comment" "$out.printed" ||
          {
            echo "roj ticket read did not print the ticket" >&2; exit 1
          }
      else taken="$taken-"; fi
    done
    machine=$(find "$home/roj/data" -path "*/journal/*.jsonl")
    : >"$out.remote"
    : >"$out.pushed"
    if [ "$store" = sync ] && git -C "$home/remote.git" rev-parse -q --verify main >/dev/null; then
      git -C "$home/remote.git" log -p --format=%B main >"$out.pushed"
      git -C "$home/remote.git" grep -h "^" main -- journal >"$out.remote" || :
    fi
    kept=$(step_keeps)
    reached=$(words_found)
    echo "$taken$(line journal "$machine")$(line project "$home/app/.roj/journal.jsonl")$(line remote "$out.remote")" \
      "kept=${kept:--} reached=${reached:--}"
  done
}

# Twelve parts at once, each a run of neighbouring cases: a case starts the program several times.
parts=12
cat >"$work/cases"
size=$(($(wc -l <"$work/cases") / parts + 1))
awk -v size=$size -v to="$work/cases" '{ print >(to "." int((NR - 1) / size)) }' "$work/cases"
pids=""
for n in $(seq 0 $((parts - 1))); do
  mkdir "$work/$n"
  [ -f "$work/cases.$n" ] || : >"$work/cases.$n"
  part "$work/$n" <"$work/cases.$n" >"$work/answers.$n" &
  pids="$pids $!"
done
for pid in $pids; do wait "$pid"; done
for n in $(seq 0 $((parts - 1))); do cat "$work/answers.$n"; done
