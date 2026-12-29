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
packages="$CARGO_TARGET_DIR/package"
cargo package --workspace --locked

# The files of the modules a source file declares behind `#[cfg(test)]`, which hold only tests.
test_files() {
  local source=$1 folder name
  case "${source##*/}" in
    lib.rs | main.rs | mod.rs) folder=${source%/*} ;;
    *) folder=${source%.rs} ;;
  esac
  awk '/^ *#\[cfg\(test\)\]/ { test = 1; next }
    /^ *(#|\/\/)/ { next }
    test && match($0, /mod [a-z0-9_]+;/) { print substr($0, RSTART + 4, RLENGTH - 5) }
    { test = 0 }' "$source" | while read -r name; do
    find "$folder/$name.rs" "$folder/$name/mod.rs" 2>/dev/null || true
  done
}
for crate in "roj-core-$roj" "roj-$roj"; do
  # cargo unpacked each package here to build it.
  sources="$packages/$crate"
  held=$(
    find "$sources" -path "$sources/tests/*"
    find "$sources/src" -name '*.rs' | while read -r source; do test_files "$source"; done
  )
  [ -z "$held" ] || fail "$crate holds tests; exclude them in its Cargo.toml: $held"
done

# cargo has just built this program from the unpacked packages.
mkdir -p "$scratch/home/.claude"
packaged() {
  env HOME="$scratch/home" USERPROFILE="$scratch/home" ROJ_HOME="$scratch/home/roj" \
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
