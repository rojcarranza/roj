#!/bin/sh
# Records which other skills of its collection the text of each starter skill names, read at the
# pack's own commits. Run it after a change to PACK in crates/roj-core/src/starter.rs:
#   sh scripts/starter-names.sh
# It needs jq and the network, and registers the collections in a scratch ROJ_HOME.
set -eu
cd "$(dirname "$0")/.."
home=$(mktemp -d "${TMPDIR:-/tmp}/starter-names.XXXXXX")
trap 'rm -rf "$home"' EXIT
export ROJ_HOME="$home/roj" GIT_TERMINAL_PROMPT=0

# newest: Roj's own collection, which has no commit in the pack.
cargo run --quiet --locked -p roj -- starter --dry-run --format json |
  jq -r '.rows[] | select(.commit != "newest") | "\(.source) \(.commit) \(.skills[])"' >"$home/pack"

cut -d ' ' -f 1,2 "$home/pack" | sort -u | while read -r source commit; do
  cargo run --quiet --locked -p roj -- add "$source" --ref "$commit" --yes --scope machine >&2
done

while read -r source commit skill; do
  collection=$home/roj/data/store/work/machine/$source
  printf '%s %s %s:' "$source" "$commit" "$skill"
  for folder in "$collection"/*/; do
    name=$(basename "$folder")
    [ "$name" != "$skill" ] || continue
    # A hyphen is part of a name here, which grep's own words end at.
    if grep -rqE "(^|[^[:alnum:]_-])$name(\$|[^[:alnum:]_-])" "$collection/$skill"; then printf ' %s' "$name"; fi
  done
  echo
done <"$home/pack" >"$home/names"
# Only now, so that a run cut short leaves the last reading as it was.
cp "$home/names" fixtures/starter/names.txt
