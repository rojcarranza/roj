#!/bin/sh
# Gives each case of R12.txt to the shipped program and prints what cases/R12.lean prints.
# Needs jq, and echo as a program: it stands in for the wiki tool and prints the page it is given.
set -eu
work=$(mktemp -d "${TMPDIR:-/tmp}/r12.XXXXXX")
trap 'rm -rf "$work"' EXIT
# The program is this case's own copy, built from the shared cache: cases beside this one write other bytes to
# target/debug/roj, and on a Mac each cargo call replaces that file while it may be running.
shared=${CARGO_BUILD_BUILD_DIR:-${CARGO_TARGET_DIR:-$PWD/target}}
CARGO_BUILD_BUILD_DIR=$shared CARGO_TARGET_DIR=$work/build cargo build --quiet --locked -p roj --bin roj
roj=$work/build/debug/roj
unset ROJ_PROFILE XDG_CONFIG_HOME INFINITARY_AXI_KEY
export HOME="$work" ROJ_FORMAT=json GIT_TERMINAL_PROMPT=0 GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
need="the payroll export fails"
pages="maple river stone"

echo '{"steps":[{"job":"known-fix","tool":"echo"},{"job":"debug"}]}' >"$work/plan"
mkdir -p "$work/pack/review" "$work/wiki"
printf -- '---\nname: review\ndescription: Use when the payroll export is reviewed\n---\n# review\n' >"$work/pack/review/SKILL.md"
(cd "$work/pack" && git init -q && git add . && git -c user.name=cases -c user.email=cases@example.com commit -qm pack)
for page in $pages; do printf '# %s\n\nThe %s page says how the export is mended.\n' "$page" "$page" >"$work/wiki/$page.md"; done

# at <arguments>: one command in the case's project. Only `ledger new` reads the plan it is given.
at() { (cd "$home/app" && ROJ_HOME="$home/roj" "$roj" --profile work "$@" <"$work/plan" 2>>"$out.log"); }
must() { "$@" >"$out" || {
  cat "$out" "$out.log" >&2
  echo "could not prepare: $*" >&2; exit 1
}; }

# prepare <store>: a home with the search of a planned run under way, whose id goes to a file.
prepare() {
  mkdir -p "$home/app"
  git init -q "$home/app"
  must at add "$work/pack" --yes --scope machine
  must at tool add echo --use "prints a page of the wiki" --outside
  must at wiki add notes --folder "$work/wiki"
  case $1 in
    project) printf '[memory]\nstore = "project"\n' >"$home/app/roj.toml" ;;
    sync)
      git init -q --bare -b main "$home/remote.git"
      must at setup --memory sync --remote "file://$home/remote.git" --yes
      ;;
  esac
  must at ledger new --need "$need" --kind bug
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
      + "|\(.outcome)|\(.lookup // "-")|\(.wiki // "-")|\(.note // "-")"' "$2" --args "$id"
}

# skill: the stored copy of the skill that a load prints.
skill() { find "$home/roj/data/store/work" -path '*/pack/review/SKILL.md'; }

# named: the pages that the text on standard input names, in their order there.
named() { tr -cs 'a-z' '\n' | grep -Ex "$(echo "$pages" | tr ' ' '|')" | awk '!seen[$0]++' | paste -sd + - | grep . || echo -; }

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
      word=${rest%%:*} last=${rest#*:}
      case $name in
        find) set -- run --run "$id" --step 1 echo "$word" ;;
        end) set -- ledger step "$id" 1 --state "done" --lookup "$word" --proof "$last" ;;
        read) set -- wiki read "notes:$word.md" ;;
        search) set -- wiki search "$word page" ;;
        route) set -- route "$word page" ;;
        load)
          printf '\nThe %s page says how the export is mended.\n' "$word" >>"$(skill)"
          set -- load pack/review --run "$id"
          ;;
        done)
          set -- "done" --run "$id" --outcome partial --note "$last"
          [ "$word" = - ] || set -- "$@" --wiki "$word"
          ;;
        sync) set -- sync ;;
        *)
          echo "not a command: $command" >&2; exit 1
          ;;
      esac
      if at "$@" >"$out.printed"; then
        taken="$taken+"
        # Without the text in what it printed, a load would show nothing about where the text goes.
        [ "$name" != load ] || grep -q "The $word page" "$out.printed" ||
          {
            echo "roj load did not print the skill's text" >&2; exit 1
          }
      else taken="$taken-"; fi
    done
    machine=$(ls "$home"/roj/data/journal/*.jsonl "$home"/roj/data/sync/work/journal/*.jsonl 2>/dev/null || :)
    : >"$out.remote"
    : >"$out.pushed"
    if [ "$store" = sync ] && git -C "$home/remote.git" rev-parse -q --verify main >/dev/null; then
      git -C "$home/remote.git" log -p --format=%B main >"$out.pushed"
      git -C "$home/remote.git" grep -h "^" main -- journal >"$out.remote" || :
    fi
    # Every file but the run's own, the index of the person's own wiki, the pages themselves and
    # the one skill that this script writes them into.
    stored=$(skill)
    outside=$({
      (cd "$home" && find app roj -type f ! -path 'roj/data/ledgers/*' ! -path 'roj/data/wiki/*' \
        ! -path "${stored#"$home/"}" -exec cat {} +)
      cat "$out.pushed"
    } | tr -d '\0' | named)
    echo "$taken$(line journal "$machine")$(line project "$home/app/.roj/journal.jsonl")$(line remote "$out.remote")" \
      "kept=$(find "$home/roj/data/ledgers" -name "*.md" -exec cat {} + | named) outside=$outside"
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
