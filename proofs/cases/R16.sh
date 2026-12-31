#!/bin/sh
# Gives each case of R16.txt to the shipped program and prints what cases/R16.lean prints.
# Needs jq. A script stands in for jira-cli: it writes down each argument it is started with.
set -eu
work=$(mktemp -d "${TMPDIR:-/tmp}/r16.XXXXXX")
trap 'rm -rf "$work"' EXIT
# The program is this case's own copy, for the reason given in cases/R12.sh.
shared=${CARGO_BUILD_BUILD_DIR:-${CARGO_TARGET_DIR:-$PWD/target}}
CARGO_BUILD_BUILD_DIR=$shared CARGO_TARGET_DIR=$work/build cargo build --quiet --locked -p roj --bin roj
roj=$work/build/debug/roj
unset ROJ_PROFILE XDG_CONFIG_HOME INFINITARY_AXI_KEY
export HOME="$work" ROJ_FORMAT=json GIT_TERMINAL_PROMPT=0 GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

echo '{"steps":[{"job":"ticket","tool":"jira"},{"job":"build"}]}' >"$work/plan"
mkdir "$work/bin"
# shellcheck disable=SC2016 # The script that is written expands them.
printf '#!/bin/sh\n[ $# -eq 0 ] && echo "[]" >>"$JIRA_ASKED"\n[ $# -eq 0 ] || { printf "[%%s]" "$@"; echo; } >>"$JIRA_ASKED"\n' >"$work/bin/jira"
chmod +x "$work/bin/jira"
export PATH="$work/bin:$PATH"

# at <arguments>: one command in the case's project. Only `ledger new` reads the plan it is given.
at() { (cd "$home/app" && ROJ_HOME="$home/roj" JIRA_ASKED="$home/asked" "$roj" --profile work "$@" <"$work/plan" 2>>"$out.log"); }
must() { "$@" >"$out" || {
  cat "$out" "$out.log" >&2
  echo "could not prepare: $*" >&2; exit 1
}; }

# prepare <yeses> <state>: a home whose plan has those yeses and whose ticket step stands there.
prepare() {
  mkdir -p "$home/app"
  git init -q "$home/app"
  # A check that the step let through would start the program too.
  printf 'version = 1\n[checks]\ntest = "jira issue list"\n' >"$home/app/roj.toml"
  must at tool add jira --use "reads Jira tickets" --outside
  printf '\n[tickets]\ntool = "jira"\n' >>"$(find "$home/roj" -name roj.toml)"
  must at ledger new --need "do the ticket" --kind feature
  jq -r .id "$out" >"$home/id"
  id=$(cat "$home/id")
  case $1 in plan | both) must at ledger approve "$id" --rev 1 ;; esac
  case $1 in step | both) must at ledger approve "$id" --rev 1 --step 1 ;; esac
  [ "$2" = planned ] || must at ledger state "$id" --to running
  case $2 in
    running) must at ledger step "$id" 1 --state running ;;
    "done")
      must at ledger step "$id" 1 --state running
      must at ledger step "$id" 1 --state "done"
      ;;
    skipped) must at ledger step "$id" 1 --state skipped --proof "the user said no" ;;
  esac
}

# Reads the cases of one part and answers them. No command here moves the step, so the cases of one
# kind of plan share a home.
part() {
  folder=$1 out=$1/out
  while IFS= read -r case; do
    yes=${case%%|*} rest=${case#*|}
    state=${rest%%|*} rest=${rest#*|}
    home=$folder/$yes-$state
    [ -d "$home" ] || prepare "$yes" "$state"
    id=$(cat "$home/id")
    name=${rest%%|*} words=""
    [ "$name" = "$rest" ] || words=${rest#*|}
    case $name in
      read)
        typed=${words%%|*}
        set -- ticket read --run "$id"
        [ "$typed" = "$words" ] || set -- "$@" --comments "${words#*|}"
        set -- "$@" -- "$typed"
        ;;
      sprint) set -- ticket sprint --run "$id" ;;
      check) set -- check test --run "$id" --step 1 ;;
      run)
        set -- run --run "$id" --step 1 jira
        while [ -n "$words" ]; do
          set -- "$@" "${words%%|*}"
          case $words in *"|"*) words=${words#*|} ;; *) words="" ;; esac
        done
        ;;
      *)
        echo "not a command: $case" >&2; exit 1
        ;;
    esac
    : >"$home/asked"
    at "$@" >"$out.printed" || :
    if [ -s "$home/asked" ]; then paste -sd " " "$home/asked"; else echo nothing; fi
  done
}

# Eight parts at once, each a run of neighbouring cases.
parts=8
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
