#!/usr/bin/env bash
# Packages the three crates as a publish would and runs the program built from the packages.
# It publishes nothing. It needs jq, the network and a checkout without uncommitted changes.
set -euo pipefail

version_of() {
  cargo metadata --no-deps --format-version 1 --locked |
    jq -r --arg name "$1" '.packages[] | select(.name == $name) | .version'
}
fail() {
  echo "package-check: $1" >&2
  exit 1
}
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

roj=$(version_of roj)

# cargo keeps a crate it unpacked by the build folder it was packaged in, its name and its version,
# so a second run in one folder builds against the first run's code. A new folder each time avoids
# that, though every dependency is compiled again. It lies outside this checkout, where Git would
# hide a program that does not read the commit from its package.
export CARGO_TARGET_DIR="$scratch/target" CARGO_BUILD_BUILD_DIR="$scratch/target"
cargo package --workspace --locked

# What those packages hold, by the list that each push is checked against too.
scripts/check-held-tests.sh

# cargo has just built this program from the unpacked packages.
mkdir -p "$scratch/home/.claude"
packaged() {
  env -u CLAUDE_CONFIG_DIR -u COPILOT_HOME -u GEMINI_CLI_HOME \
    HOME="$scratch/home" USERPROFILE="$scratch/home" ROJ_HOME="$scratch/home/roj" \
    "$CARGO_TARGET_DIR/debug/roj" "$@"
}
said=$(packaged --version)
echo "$said"
case "$said" in
  "roj $roj  commit: $(git rev-parse HEAD | cut -c 1-7)  target: "*) ;;
  *) fail "the packaged program does not name the commit it was packaged from" ;;
esac
packaged route "fix the failing login test" --agent
packaged setup --hosts claude-code --agent
for file in skills/roj/SKILL.md skills/roj-wiki/SKILL.md agents/roj-crew.md agents/roj-wiki.md; do
  [ -s "$scratch/home/.claude/$file" ] || fail "the packaged program did not write $file"
done
