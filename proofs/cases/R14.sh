#!/bin/sh
# Answers the cases of R14.txt with the shipped program (R14.lean says what a case holds).
# Each case is a home whose roj.toml, roj.lock and store hold those facts. `roj list` says the state,
# and the commands `roj doctor` prints as the way out are run in that home until the state is at rest.
# Needs Git and jq.
set -eu
work=$(mktemp -d "${TMPDIR:-/tmp}/r14.XXXXXX")
trap 'rm -rf "$work"' EXIT
work=$(cd "$work" && pwd -P)
# The program is this case's own copy, built from the shared cache: cases beside this one write other bytes to
# target/debug/roj, and on a Mac each cargo call replaces that file while it may be running.
shared=${CARGO_BUILD_BUILD_DIR:-${CARGO_TARGET_DIR:-$PWD/target}}
CARGO_BUILD_BUILD_DIR=$shared CARGO_TARGET_DIR=$work/build cargo build --quiet --locked -p roj >&2
roj=$work/build/debug/roj
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 ROJ_FORMAT=json HOME="$work/home" ROJ_HOME="$work/one"
mkdir -p "$HOME"
cd "$HOME"

# commit <text of the skill's line that upstream changes>
commit() {
  mkdir -p "$work/pack/skills/tdd"
  printf -- '---\nname: tdd\ndescription: Tests first.\n---\n\n%s\n\nRun it.\n\nWatch it fail.\n' "$1" >"$work/pack/skills/tdd/SKILL.md"
  git -C "$work/pack" add -A
  git -C "$work/pack" -c user.name=Test -c user.email=test@example.com commit -qm "$1"
}
store=store/work/machine/pack
paths() {
  config=$ROJ_HOME/config
  data=$ROJ_HOME/data
}
git init -q "$work/pack"
commit "Write the test."
"$roj" add "$work/pack" --skill tdd --yes >/dev/null
ROJ_HOME=$work/two
commit "Write one test."
"$roj" add "$work/pack" --skill tdd --yes >/dev/null
# Both refs a case names hold the newest commit, and repository 2 is the same one at another address.
git -C "$work/pack" branch ref1
git -C "$work/pack" branch ref2
git clone -q "$work/pack" "$work/moved"
for ref in ref1 ref2; do git -C "$work/moved" branch -q "$ref" "origin/$ref"; done

repo() { if [ "$1" = 1 ]; then echo "$work/pack"; else echo "$work/moved"; fi; }
home() { if [ "$1" = 2 ]; then echo "$work/two"; else echo "$work/one"; fi; }
part() { printf '%s' "$1" | cut -d : -f "$2"; }

state() {
  "$roj" list | jq -r 'if (.skills | length) == 0 then "gone" else .skills[0].state end'
}

# run <command as the way out names it>
run() {
  case $1 in
    "roj doctor --fix") "$roj" doctor --fix ;;
    "roj update <skill>")
      "$roj" update pack/tdd --yes && return
      # An edit that clashes with upstream: the refusal names the way on.
      if "$roj" update pack/tdd --yes | jq -e '.error.next | contains("--resolve mine")'; then
        "$roj" update pack/tdd --resolve mine --yes
      fi
      ;;
    "roj add <source> --adopt <path>") "$roj" add "$work/pack" --skill tdd --adopt "$data/$store/tdd" --yes ;;
    *)
      echo "R14.sh cannot run the way out '$1'" >&2; exit 1
      ;;
  esac >/dev/null 2>&1 || true
}

# Everything the state is made of.
facts() { cat "$config/roj.toml" "$config/roj.lock" "$data/$store/.meta/tdd.toml" "$data/$store/tdd/SKILL.md" 2>/dev/null || true; }

answer() { # line, locked, copy, first
  line=$1 locked=$2 copy=$3 first=$4
  ROJ_HOME=$work/case$number
  paths
  mkdir -p "$config" "$data/store/pristine/pack" "$data/$store/.meta"
  for from in one two; do cp -R "$work/$from/data/store/pristine/pack/." "$data/store/pristine/pack/"; done

  echo 'version = 1' >"$config/roj.toml"
  if [ "$line" != - ]; then
    printf '\n[[source]]\nname = "pack"\nrepo = "%s"\nskills = ["tdd"]\n' "$(repo "$(part "$line" 1)")" >>"$config/roj.toml"
    [ "$(part "$line" 2)" = - ] || printf 'ref = "ref%s"\n' "$(part "$line" 2)" >>"$config/roj.toml"
  fi
  if [ "$locked" != - ]; then
    sed "s|^repo = .*|repo = \"$(repo "$(part "$locked" 1)")\"|" "$(home "$(part "$locked" 3)")/config/roj.lock" >"$config/roj.lock"
    [ "$(part "$locked" 2)" = - ] || printf 'ref = "ref%s"\n' "$(part "$locked" 2)" >>"$config/roj.lock"
  fi
  if [ "$copy" != - ]; then
    from=$(home "$(part "$copy" 1)")/data/$store
    cp -R "$from/tdd" "$data/$store/tdd"
    [ "$(part "$copy" 1)" = "?" ] || cp "$from/.meta/tdd.toml" "$data/$store/.meta/"
    case $(part "$copy" 2) in
      edited) echo "Mine." >>"$data/$store/tdd/SKILL.md" ;;
      clash) sed 's/^Write the test\.$/Write my test./' "$from/tdd/SKILL.md" >"$data/$store/tdd/SKILL.md" ;;
    esac
  fi

  now=$(state)
  said=$now
  while [ "$now" != gone ] && [ "$now" != current ] && [ "$now" != edited ]; do
    out=$("$roj" doctor | jq -r '.warnings[] | select(startswith("pack/tdd is "))')
    ways=$(printf '%s\n' "$out" | grep -oE 'roj (doctor --fix|update <skill>|add <source> --adopt <path>)')
    [ "$first" = first ] || ways=$(printf '%s\n' "$ways" | sed '1!G;h;$!d')
    before=$(facts)
    while IFS= read -r way; do
      run "$way" </dev/null
      [ "$(facts)" = "$before" ] || break
    done <<WAYS
$ways
WAYS
    # No command named changed anything, so this state has no way out.
    [ "$(facts)" != "$before" ] || break
    now=$(state)
    said="$said $now"
  done
  echo "$said"
  rm -rf "$ROJ_HOME"
}

# Four at a time; each writes its own numbered answers, so they come out in the order of the cases.
cat >"$work/cases"
for worker in 0 1 2 3; do
  awk -v worker="$worker" 'NR % 4 == worker { print NR, $0 }' "$work/cases" | while read -r number case; do
    # shellcheck disable=SC2086 # the four parts of a case
    answer $case >"$work/answer$number"
  done &
done
wait
number=0
while read -r _; do
  number=$((number + 1))
  cat "$work/answer$number"
done <"$work/cases"
