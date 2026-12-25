#!/usr/bin/env bash
# Gate rule: every test file names the intent it checks (spec chapter 9).
# `main.rs` and `support.rs` of a test folder only declare modules and share fixtures.
set -euo pipefail
files=$(find crates/*/tests -name '*.rs' ! -name main.rs ! -name support.rs | sort)
status=0
for f in $files; do
  if ! grep -q "Intent:" < <(head -n 5 "$f"); then
    echo "$f: no 'Intent:' line in its first five lines" >&2
    status=1
  fi
done
exit $status
