#!/usr/bin/env bash
# Packages the three crates as a publish would, runs the program built from the packages, and
# refuses a roj-wiki whose code differs from the version of the same number on crates.io.
# It publishes nothing. It needs jq, the network and a checkout without uncommitted changes.
set -euo pipefail

target=$(cargo metadata --no-deps --format-version 1 --locked | jq -r .target_directory)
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

wiki=$(version_of roj-wiki)
roj=$(version_of roj)

# cargo keeps a crate it unpacked by the folder it was packaged in, its name and its version, so
# a second run in one folder builds against the first run's code. A new folder each time avoids
# that, and lies outside this checkout, where Git would hide a program that does not read the
# commit from its package. The other crates' builds are reused from the usual folder.
packages="$scratch/target/package"
CARGO_BUILD_BUILD_DIR="$target" cargo package --workspace --locked --target-dir "$scratch/target"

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
    "$scratch/target/debug/roj" "$@"
}
said=$(packaged --version)
echo "$said"
case "$said" in
  "roj $roj  commit: $(git rev-parse HEAD | cut -c 1-7)  target: "*) ;;
  *) fail "the packaged program does not name the commit it was packaged from" ;;
esac
packaged route "fix the failing login test" --agent
packaged setup --hosts claude-code --agent
for file in skills/roj/SKILL.md agents/roj-crew.md; do
  [ -s "$scratch/home/.claude/$file" ] || fail "the packaged program did not write $file"
done

# The code of an unpacked roj-wiki, and the parts of its manifest that change what it builds.
# The readme, the oldest Rust and the lock file can change without a new version.
code_of() {
  tar -xzf "$1" -C "$2" --strip-components 1
  cargo metadata --no-deps --format-version 1 --manifest-path "$2/Cargo.toml" |
    jq -S '.packages[0] | {edition, features, dependencies: [.dependencies[]
      | select(.kind != "dev")
      | {name, rename, req, kind, target, optional, features, uses_default_features}]}' >"$2/builds.json"
}
# The index lists every version ever published, yanked ones too. A failed download fails here.
curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$scratch/index" \
  https://index.crates.io/ro/j-/roj-wiki
sum=$(jq -r --arg v "$wiki" 'select(.vers == $v) | .cksum' "$scratch/index")
if [ -z "$sum" ]; then
  echo "roj-wiki $wiki is not on crates.io yet, so there is nothing to compare it with"
  exit 0
fi
curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$scratch/published.crate" \
  "https://static.crates.io/crates/roj-wiki/roj-wiki-$wiki.crate"
echo "$sum  $scratch/published.crate" | sha256sum --check --status ||
  fail "the downloaded roj-wiki $wiki does not match its checksum"
mkdir "$scratch/published" "$scratch/here"
code_of "$scratch/published.crate" "$scratch/published"
code_of "$packages/roj-wiki-$wiki.crate" "$scratch/here"
for part in src builds.json; do
  diff -r "$scratch/published/$part" "$scratch/here/$part" ||
    fail "roj-wiki $wiki is on crates.io with other code: raise its version in crates/roj-wiki/Cargo.toml and Cargo.toml"
done
echo "roj-wiki $wiki has the code published on crates.io"
