#!/usr/bin/env bash
# Runs the gate's macOS job on this Mac, as a change needs before merge unless
# scripts/linux-only-change.sh lists all its files (GitHub runs that job only on main), and prints
# the commit status that records the result.
#
# Usage: [MAC_CHECK_PROCESSORS=<number>] scripts/mac-check.sh [commit]
# Exit: 0 the job passed, 1 it failed, 2 it could not run and there is nothing to record.
#
# It runs the commit's code under your account, in a scratch home and with a clean
# environment but no sandbox, so it takes only commits on a branch of the
# project itself, never a fork's.
# It installs nothing.
#
# It builds and tests on 4 processors unless MAC_CHECK_PROCESSORS says another number, so the
# Mac keeps room for other work.
set -euo pipefail

project=https://github.com/rojcarranza/roj

cannot() {
  echo "mac-check: $1" >&2
  exit 2
}

[ "$(uname -s)" = Darwin ] || cannot "this is not a Mac"
processors=${MAC_CHECK_PROCESSORS:-4}
[[ $processors =~ ^[1-9][0-9]*$ ]] ||
  cannot "MAC_CHECK_PROCESSORS is '$processors', not a number of processors"
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}
# The job's PATH gets these tools and no folder of yours. rustup from Homebrew or Nix leaves
# them outside CARGO_HOME, so one missing there comes from your PATH.
tools=()
for tool in cargo cargo-nextest cargo-clippy cargo-fmt rustc; do
  path=$cargo_home/bin/$tool
  [ -x "$path" ] || path=$(type -P "$tool") || cannot "$tool is not in $cargo_home/bin or on PATH"
  # A link to a relative path would be read from the link's own folder.
  [[ $path = /* ]] || path=$PWD/$path
  tools+=("$path")
done

# The branches come from the project's address and not from refs/remotes/origin, which can hold a
# fork's commits: origin may be a fork, and a clone may fetch every pull request into that folder.
branches=$(git ls-remote --heads "$project") || cannot "could not list the branches of $project"
cut -f 2 <<<"$branches" | git fetch --quiet --no-tags --no-write-fetch-head --stdin "$project" ||
  cannot "could not fetch $project"
sha=$(git rev-parse --verify --quiet "${1:-HEAD}^{commit}") || cannot "no commit named ${1:-HEAD}"
base="" ours=""
while read -r tip branch; do
  [ "$branch" != refs/heads/main ] || base=$tip
  if git merge-base --is-ancestor "$sha" "$tip" 2>/dev/null; then ours=yes; fi
done <<<"$branches"
[ -n "$ours" ] ||
  cannot "$sha is on no branch of $project; push it first (a fork's commits are not run)"

start=$PWD
disk=""
scratch=$(mktemp -d)
tree="$scratch/roj"
# shellcheck disable=SC2317,SC2329 # the EXIT trap calls it; 0.9.0, as in Ubuntu 24.04, reports SC2317
cleanup() {
  cd "$start"
  git worktree remove --force "$tree" >/dev/null 2>&1 || true
  # Before the folder it is mounted in, and by force: a program still using it would keep its memory.
  [ -z "$disk" ] || hdiutil detach -quiet -force "$disk" || true
  rm -rf "$scratch"
}
trap cleanup EXIT
trap 'exit 2' INT TERM HUP
mkdir -p "$scratch/home" "$scratch/tmp" "$scratch/dist" "$scratch/bin"
# Each link keeps the tool's name, not its target's: rustup picks the tool by that name.
for path in "${tools[@]}"; do
  ln -s "$path" "$scratch/bin/"
done

# The job's temporary folder is in memory: the tests save very often, each save waits until the
# disk holds it, and that was more than half of their time. GitHub's macOS job uses a disk.
# The size counts blocks of 512 bytes, so this is 1 GiB; memory is taken only as files fill it.
disk=$(hdiutil attach -nomount ram://2097152 2>/dev/null | tr -d '[:space:]') ||
  cannot "could not make a disk in memory"
volume=roj-mac-check-$$
newfs_apfs -v "$volume" "$disk" >/dev/null || cannot "could not format the disk in memory"
diskutil mount nobrowse -mountPoint "$scratch/tmp" "$volume" >/dev/null ||
  cannot "could not mount the disk in memory"

# GitHub tests a pull request merged into main, so this does too.
git worktree add --quiet --detach "$tree" "$base"
git -C "$tree" -c user.name=mac-check -c user.email=mac-check@localhost \
  merge --quiet --no-commit --no-ff "$sha" >/dev/null ||
  cannot "$sha does not merge cleanly into main"

# The dist version and checksums go with the release workflow's version.
dist_version=0.34.0
if [ "$("$cargo_home/bin/dist" --version 2>/dev/null)" != "cargo-dist $dist_version" ]; then
  case "$(uname -m)" in
    arm64) arch=aarch64 sum=d1eec30e63eed23e5a5bd48fe96eae314799811bffca254ec1d2264638ba1890 ;;
    x86_64) arch=x86_64 sum=6aa89bb1e7c18f51ae8b148ce2fc6ab00ac46ed8173d4f2ed9afa12101218773 ;;
    *) cannot "no dist build for $(uname -m)" ;;
  esac
  name="cargo-dist-$arch-apple-darwin"
  curl --proto '=https' --tlsv1.2 -fsSL -o "$scratch/dist/$name.tar.xz" \
    "https://github.com/axodotdev/cargo-dist/releases/download/v$dist_version/$name.tar.xz" ||
    cannot "could not download dist"
  echo "$sum  $scratch/dist/$name.tar.xz" | shasum -a 256 --check --status ||
    cannot "the downloaded dist does not match its checksum"
  tar -xf "$scratch/dist/$name.tar.xz" -C "$scratch/dist"
  ln -s "$scratch/dist/$name/dist" "$scratch/bin/"
else
  ln -s "$cargo_home/bin/dist" "$scratch/bin/"
fi

# A clean environment, as on a runner: no tokens, git settings or other tools of yours.
clean() {
  env -i CI=true HOME="$scratch/home" TMPDIR="$scratch/tmp" \
    CARGO_HOME="$cargo_home" RUSTUP_HOME="$rustup_home" RUSTUP_AUTO_INSTALL=0 \
    CARGO_BUILD_JOBS="$processors" NEXTEST_TEST_THREADS="$processors" \
    PATH="$scratch/bin:/usr/bin:/bin:/usr/sbin:/sbin" "$@"
}
cd "$tree"
clean cargo --version ||
  cannot "the toolchain in rust-toolchain.toml is not installed: rustup toolchain install"

status=0
clean bash scripts/macos-job.sh || status=$?
# A signal means the run was stopped, not that the job failed.
[ "$status" -le 128 ] || cannot "the run was stopped"

if [ "$status" -eq 0 ]; then
  state=success word=Passed
else
  state=failure word=Failed
  status=1
fi
description="$word on macOS $(sw_vers -productVersion) $(uname -m), merged into main ${base:0:7}"
record=$(printf '{"state":"%s","context":"test and install command (own Mac)","description":"%s"}' \
  "$state" "$description")
echo
echo "$description: $sha"
echo "Record it on the commit:"
echo "  echo '$record' | gh api repos/rojcarranza/roj/statuses/$sha --input -"
exit "$status"
