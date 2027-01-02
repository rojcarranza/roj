#!/usr/bin/env bash
# Builds the release files and the one shell installer the way a release does, then runs
# the install line that docs/install.md documents against the local files, and checks that
# the program runs in the same shell and that `roj init` set the scratch home up. The gate
# runs it in Git Bash on the Windows runner.
set -euo pipefail

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
host=$(rustc -vV | sed -n 's/^host: //p')

dist build --artifacts=local --target "$host" --tag "v$version"
dist build --artifacts=global --tag "v$version"

dir="$(pwd)/target/distrib"
if command -v cygpath >/dev/null 2>&1; then
  dir=$(cygpath -m "$dir")
  url="file:///$dir"
  url_prefix="file:///"
else
  url="file://$dir"
  url_prefix="file://"
fi

home=$(mktemp -d)
export HOME="$home" USERPROFILE="$home"
# The installer and the uninstall step below also read these, so keep them inside
# the scratch home; otherwise a local run would touch the caller's real folders.
unset XDG_CONFIG_HOME XDG_DATA_HOME ZDOTDIR CLAUDE_CONFIG_DIR COPILOT_HOME GEMINI_CLI_HOME
mkdir -p "$home/AppData/Roaming" "$home/AppData/Local"
if command -v cygpath >/dev/null 2>&1; then
  APPDATA=$(cygpath -w "$home/AppData/Roaming")
  LOCALAPPDATA=$(cygpath -w "$home/AppData/Local")
else
  APPDATA="$home/AppData/Roaming"
  LOCALAPPDATA="$home/AppData/Local"
fi
export APPDATA LOCALAPPDATA

# The documented line, with its address pointed at the local files. The https-only flags are
# dropped because they refuse a file address; the rest of the line runs as written, in one
# shell, so the line's own export is what puts roj on the PATH for `roj init`.
documented=$(sed -n '/roj-installer\.sh | sh/p' docs/install.md | head -n 1)
prefix="curl --proto '=https' --tlsv1.2 -LsSf https://github.com/rojcarranza/roj/releases/latest/download/roj-installer.sh"
if [ "${documented#"$prefix"}" = "$documented" ] || [ "${documented%roj init}" = "$documented" ]; then
  echo "docs/install.md has no install line that starts with the download and ends with roj init" >&2
  exit 1
fi
line="curl -LsSf $url/roj-installer.sh${documented#"$prefix"}"

# The pack's commits exist only on GitHub, so its address is sent to an empty folder: every
# collection is then unreachable, which makes the exit code 1 and needs no network. A
# machine with Claude Code is stood in for by its folder.
mkdir -p "$home/.claude" "$home/empty-github"
empty="$home/empty-github"
if command -v cygpath >/dev/null 2>&1; then empty=$(cygpath -m "$empty"); fi
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0="url.$url_prefix$empty/.insteadOf" GIT_CONFIG_VALUE_0="https://github.com/"
export ROJ_DOWNLOAD_URL="$url" ROJ_FORMAT=agent
status=0
bash -c "$line" >"$home/init.out" 2>"$home/init.err" || status=$?
cat "$home/init.out" "$home/init.err"
unset GIT_CONFIG_COUNT GIT_CONFIG_KEY_0 GIT_CONFIG_VALUE_0 ROJ_DOWNLOAD_URL ROJ_FORMAT
if [ "$status" -ne 1 ]; then
  echo "the install line ended with exit code $status; 1 was expected, for the unreachable collections only" >&2
  exit 1
fi
left=$(grep -c 'left out: ' "$home/init.out" || true)
# With no skill registered, doctor names the skill each playbook job misses, and nothing else.
missed=$(grep -c '^    job [a-z-]*: .* is not registered and nothing stands in; to get it: roj add ' "$home/init.out") || true
if [ "$left" -ne 7 ] || [ "$missed" -eq 0 ] || ! grep -q "^  problems\[$missed\]:" "$home/init.out"; then
  echo "roj init did not leave out exactly the seven unreachable collections and run doctor with no problem but the skills they hold" >&2
  exit 1
fi
embedded=crates/roj-core/embedded
for f in "$embedded"/skills/*/*.md "$embedded"/agents/*.md; do
  f=.claude/${f#"$embedded"/}
  if ! grep -q 'written by roj setup' "$home/$f"; then
    echo "roj init did not write $f" >&2
    exit 1
  fi
done
echo "the install line installs roj and roj init sets the home up"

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
  *)
    echo "unexpected version output: $out" >&2; exit 1
    ;;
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
# The backticks are the literal fence lines of the docs, not a command substitution.
# shellcheck disable=SC2016
removal=$(sed -n '/^## Uninstall/,$p' docs/install.md | sed -n '/^```sh$/,/^```$/p' | sed '1d;$d')
bash -c "$removal"
left=$(bash -lc true 2>&1 || true)
if [ -n "$left" ] || grep -rqs '/roj/env\.sh"$' "$home"/.profile "$home"/.bashrc "$home"/.bash_profile "$home"/.bash_login "$home"/.zshrc "$home"/.zshenv; then
  echo "the documented uninstall left a start-up line or a shell error: $left" >&2
  exit 1
fi
echo "uninstall leaves a clean shell"
