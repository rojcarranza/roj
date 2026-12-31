#!/bin/sh
# Gives each case of R11.txt to the shipped program, in a home of its own, and prints what cases/R11.lean prints.
# Needs jq, uname as the tool that a run counts and date as the one that its search names.
set -eu
work=$(mktemp -d "${TMPDIR:-/tmp}/r11.XXXXXX")
trap 'rm -rf "$work"' EXIT
# The program is this case's own copy, built from the shared cache: cases beside this one write other bytes to
# target/debug/roj, and on a Mac each cargo call replaces that file while it may be running.
shared=${CARGO_BUILD_BUILD_DIR:-${CARGO_TARGET_DIR:-$PWD/target}}
CARGO_BUILD_BUILD_DIR=$shared CARGO_TARGET_DIR=$work/build cargo build --quiet --locked -p roj --bin roj
roj=$work/build/debug/roj
unset ROJ_PROFILE XDG_CONFIG_HOME INFINITARY_AXI_KEY
export HOME="$work" ROJ_FORMAT=json GIT_TERMINAL_PROMPT=0 GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

echo '{"steps":[{"job":"known-fix","tool":"date"},{"job":"debug"}]}' >"$work/plan"
# as <profile> <arguments>: one command in the case's project, with no profile set where it is `-`.
# Only `ledger new` reads the plan it is given.
as() {
  profile=$1; shift
  [ "$profile" = - ] || set -- --profile "$profile" "$@"
  (cd "$home/app" && ROJ_HOME="$home/roj" "$roj" "$@" <"$work/plan" 2>>"$out.log")
}
must() { "$@" >"$out" || {
  cat "$out" "$out.log" >&2
  echo "could not prepare: $*" >&2; exit 1
}; }

home=$work/first out=$work/out
mkdir -p "$home/app" "$work/pack/review"
printf -- '---\nname: review\ndescription: Use when the payroll export is reviewed\n---\n# review\n' >"$work/pack/review/SKILL.md"
(cd "$work/pack" && git init -q && git add . && git -c user.name=cases -c user.email=cases@example.com commit -qm pack)
git init -q "$home/app"
must as work add "$work/pack" --yes --scope machine
must as work tool add uname --use "names the system"
must as work tool add date --use "stands in for the search"

# plan <profile>: a plan with the yeses given and its search under way; prints the run's id.
plan() {
  must as "$1" ledger new --need "review the payroll export" --kind bug
  id=$(jq -r .id "$out")
  must as "$1" ledger approve "$id" --rev 1
  must as "$1" ledger approve "$id" --rev 1 --step 1
  must as "$1" ledger state "$id" --to running
  must as "$1" ledger step "$id" 1 --state running
}

# Reads the cases of one part and answers them in the folder of that part.
part() {
  home=$1/home out=$1/out
  while read -r store commands; do
    rm -rf "$home"
    cp -R "$work/first" "$home"
    if [ "$store" = shared ]; then printf '[memory]\nstore = "project"\n' >"$home/app/roj.toml"; fi
    taken="" ids=""
    for command in $commands; do
      profile=${command%%:*} rest=${command#*:}
      name=${rest%%:*} run=${rest#*:}
      case $name in
        plan)
          plan "$profile"
          ids="$ids $id"
          taken="$taken+"; continue
          ;;
        open)
          must as "$profile" load pack/review
          ids="$ids $(jq -r .run "$out")"
          taken="$taken+"; continue
          ;;
      esac
      # shellcheck disable=SC2086 # one word for each run
      set -- $ids
      shift $((run - 1))
      id=$1
      case $name in
        load) set -- load pack/review --run "$id" ;;
        tool) set -- run --run "$id" uname ;;
        search) set -- ledger step "$id" 1 --state done --lookup hit --proof "a title and a link" ;;
        partial | dropped) set -- "done" --run "$id" --outcome "$name" ;;
        *)
          echo "not a command: $command" >&2; exit 1
          ;;
      esac
      if as "$profile" "$@" >/dev/null; then taken="$taken+"; else taken="$taken-"; fi
    done
    answer=$taken
    for file in default personal work shared; do
      path=$home/roj/data/journal/$file.jsonl
      [ "$file" != shared ] || path=$home/app/.roj/journal.jsonl
      [ -f "$path" ] || continue
      answer="$answer$(jq -rsj --arg file "$file" --arg ids "$ids" '
        ($ids | split(" ") | map(select(. != ""))) as $ids
        | group_by([.profile, (.id as $id | $ids | index($id))])[] | max_by(.seq)
        | " \($file)/\(.profile)/\(.id as $id | $ids | index($id) + 1)=\(if .skills == [] then "-" else .skills | join(",") end),"
          + "\([.tools[].count] | add // 0),\(.outcome),\(.lookup // "-")"' "$path")"
    done
    for profile in default personal work; do
      must as "$profile" route "review the payroll export"
      answer="$answer $(jq -r --arg profile "$profile" '.candidates[] | select(.name == "pack/review").used_here
        | "\($profile)~\(.runs)/\(.partial)/\(.dropped)"' "$out")"
    done
    echo "$answer"
  done
}

# Six parts at once, each a run of neighbouring cases: a case starts the program several times.
parts=6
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
