#!/usr/bin/env bash
# The one list of files that need no Windows or Mac run before merge. A file belongs here only
# if no test and no step of scripts/install-smoke.sh reads it.
#
# Usage: scripts/linux-only-change.sh <base commit> <head commit>
# Exit: 0 when every changed file is on the list; anything else means the change runs everything.
set -euo pipefail

# --no-renames names both ends of a move, so code moved into docs/ still counts as code.
files=$(git diff --name-only --no-renames "$1" "$2")
[ -n "$files" ] || exit 1
while IFS= read -r file; do
  case $file in
    # install-smoke.sh runs the commands this page gives.
    docs/install.md) ;;
    AGENTS.md | CLAUDE.md | README.md | VISION.md | docs/* | \
      scripts/plan-first.sh | scripts/proofs.sh | .github/workflows/plan-first.yml) continue ;;
  esac
  echo "$file needs the Windows and Mac runs"
  exit 1
done <<<"$files"
