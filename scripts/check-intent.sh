#!/usr/bin/env bash
# Gate rule: every test file names the intent it checks (spec chapter 9).
set -euo pipefail
status=0
for f in crates/*/tests/*.rs; do
  if ! head -n 5 "$f" | grep -q "Intent:"; then
    echo "$f: no 'Intent:' line in its first five lines" >&2
    status=1
  fi
done
exit $status
