#!/usr/bin/env bash
# Publishes to crates.io each crate of the workspace whose version is not there yet. cargo uploads
# a crate after the ones it depends on, so a run after a partial failure finishes the rest.
# It needs jq, the network and a checkout without uncommitted changes.
#
# Usage: scripts/publish-crates.sh            packages and builds those crates; uploads nothing
#        scripts/publish-crates.sh --upload   uploads them, which cannot be undone; builds nothing
set -euo pipefail

case "$#:${1-}" in
  0:) how=(--dry-run) ;;
  # The upload holds the token, and a build runs code of every dependency, so it never builds.
  1:--upload) how=(--no-verify) ;;
  *)
    echo "usage: scripts/publish-crates.sh [--upload]" >&2
    exit 2
    ;;
esac

# The path crates.io's index gives a crate.
index_path() {
  case ${#1} in
    1 | 2) echo "${#1}/$1" ;;
    3) echo "3/${1:0:1}/$1" ;;
    *) echo "${1:0:2}/${1:2:2}/$1" ;;
  esac
}

crates=$(cargo metadata --no-deps --format-version 1 --locked |
  jq -r '.packages[] | select(.publish != []) | "\(.name) \(.version)"')
missing=()
while read -r name version; do
  # A failed answer stops here, also for a crate crates.io has never seen: a workflow's
  # short-lived token cannot publish the first version of one.
  if ! versions=$(curl --proto '=https' --tlsv1.2 -sSf --retry 3 \
    "https://index.crates.io/$(index_path "$name")"); then
    echo "publish-crates: crates.io did not list the versions of $name" >&2
    exit 1
  fi
  # Anything but lines about this crate, such as an empty answer or a web page, is no version list.
  # A yanked version is listed too, and cannot be uploaded again either.
  if ! listed=$(jq -s --arg name "$name" --arg version "$version" \
    'if length > 0 and all(.name == $name) then any(.vers == $version) else error("no version list") end' \
    <<<"$versions"); then
    echo "publish-crates: crates.io's answer for $name is not its list of versions" >&2
    exit 1
  fi
  if [ "$listed" = true ]; then
    echo "$name $version is already on crates.io"
  else
    missing+=(--package "$name")
  fi
done <<<"$crates"
if [ "${#missing[@]}" -eq 0 ]; then
  echo "nothing to publish"
  exit 0
fi

# A new folder each time, for the reason scripts/package-check.sh gives.
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export CARGO_TARGET_DIR="$scratch/target" CARGO_BUILD_BUILD_DIR="$scratch/target"
cargo publish --locked "${how[@]}" "${missing[@]}"
