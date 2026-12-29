#!/usr/bin/env bash
# Gate rule: no code file over 1,000 lines (AGENTS.md).
set -euo pipefail
status=0
# Read line by line: the Mac runs this with a bash that has no `mapfile`.
while IFS= read -r f; do
  lines=$(awk 'END { print NR }' "$f")
  if [ "$lines" -gt 1000 ]; then
    echo "$f: $lines lines, and a code file has at most 1,000" >&2
    status=1
  fi
done < <(git ls-files -- '*.rs' '*.py' '*.sh' '*.lean' '*.tla' '*.yml' .githooks)
exit $status
