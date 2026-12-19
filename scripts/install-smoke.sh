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
# The installer and the uninstall step below also read these, so keep them inside
# the scratch home; otherwise a local run would touch the caller's real folders.
unset XDG_CONFIG_HOME XDG_DATA_HOME ZDOTDIR
mkdir -p "$home/AppData/Roaming" "$home/AppData/Local"
if command -v cygpath >/dev/null 2>&1; then
  APPDATA=$(cygpath -w "$home/AppData/Roaming")
  LOCALAPPDATA=$(cygpath -w "$home/AppData/Local")
else
  APPDATA="$home/AppData/Roaming"
  LOCALAPPDATA="$home/AppData/Local"
fi
export APPDATA LOCALAPPDATA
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

# Uninstall: deleting only the program and the folders leaves the start-up lines
# pointing at a missing env script, so every new shell prints an error. Check that
# first, then run the removal block that docs/install.md gives and check the shell is clean.
rm -f "$home/.local/bin/roj" "$home/.local/bin/roj.exe"
rm -rf "$home/.config/roj" "$home/.local/share/roj" "$home/AppData/Roaming/roj" "$home/AppData/Local/roj"
if [ -z "$(bash -lc true 2>&1)" ]; then
  echo "deleting only the folders left a clean shell; the uninstall docs would not be needed" >&2
  exit 1
fi
removal=$(sed -n '/^## Uninstall/,$p' docs/install.md | sed -n '/^```sh$/,/^```$/p' | sed '1d;$d')
bash -c "$removal"
left=$(bash -lc true 2>&1 || true)
if [ -n "$left" ] || grep -rqs '/roj/env\.sh"$' "$home"/.profile "$home"/.bashrc "$home"/.bash_profile "$home"/.bash_login "$home"/.zshrc "$home"/.zshenv; then
  echo "the documented uninstall left a start-up line or a shell error: $left" >&2
  exit 1
fi
echo "uninstall leaves a clean shell"
