#!/usr/bin/env bash
# Gate rule: every test file names the intent it checks (spec chapter 9).
# `main.rs` and `support.rs` of a test folder only declare modules and share fixtures.
set -euo pipefail
status=0
while IFS= read -r f; do
  if ! head -n 5 "$f" | grep -q "Intent:"; then
    echo "$f: no 'Intent:' line in its first five lines" >&2
    status=1
  fi
done < <(find crates/*/tests -name '*.rs' ! -name main.rs ! -name support.rs | sort)
exit $status
