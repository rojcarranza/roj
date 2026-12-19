#!/usr/bin/env bash
# Builds the release files and the one shell installer the way a release does,
# then runs that installer in this shell against the local files and checks that
# the installed program runs. The gate runs it in Git Bash on the Windows runner.
set -euo pipefail

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
host=$(rustc -vV | sed -n 's/^host: //p')

dist build --artifacts=local --target "$host" --tag "v$version"
dist build --artifacts=global --tag "v$version"

dir="$(pwd)/target/distrib"
if command -v cygpath >/dev/null 2>&1; then
  dir=$(cygpath -m "$dir")
  url="file:///$dir"
else
  url="file://$dir"
fi

home=$(mktemp -d)
export HOME="$home" USERPROFILE="$home"
ROJ_DOWNLOAD_URL="$url" sh target/distrib/roj-installer.sh

# A person's next step is a fresh login shell, which finds roj only through the
# start-up files the installer wrote; check that before this script sets PATH itself.
# It must be the roj just installed, not one already on the inherited PATH.
found=$(bash -lc 'command -v roj' || true)
if [ -z "$found" ] || [ "$(dirname "$found")" != "$home/.local/bin" ]; then
  echo "a fresh login shell does not find the installed roj (found: ${found:-nothing})" >&2
  exit 1
fi

export PATH="$home/.local/bin:$PATH"
out=$(roj --version)
echo "$out"
case "$out" in
  "roj $version "*"target: $host"*) ;;
  *) echo "unexpected version output: $out" >&2; exit 1 ;;
esac
