#!/usr/bin/env bash
# Gate rule: no published package holds a file that is there for the tests alone: one under
# `tests/`, or the file of a module declared behind `#[cfg(test)]`.
# Run from the repository's root. It asks cargo what each package would hold and builds nothing.
set -euo pipefail

# The files of the modules a source file declares behind `#[cfg(test)]`, which hold only tests.
test_files() {
  local source=$1 folder name
  case "${source##*/}" in
    lib.rs | main.rs | mod.rs) folder=${source%/*} ;;
    *) folder=${source%.rs} ;;
  esac
  awk '/^ *#\[cfg\(test\)\]/ { test = 1; next }
    /^ *(#|\/\/)/ { next }
    test && match($0, /mod [a-z0-9_]+;/) { print substr($0, RSTART + 4, RLENGTH - 5) }
    { test = 0 }' "$source" | while read -r name; do
    find "$folder/$name.rs" "$folder/$name/mod.rs" 2>/dev/null || true
  done
}

# Of the files listed for the package in `$1`, those that are there for the tests alone.
# A function, since dod counts no line that stands inside `$(...)` itself.
held_in() {
  local file
  cd "$1"
  while read -r file; do
    case $file in
      tests/*) echo "$file" ;;
      src/*.rs)
        test_files "$file" | while read -r test_file; do
          if grep -Fxq "$test_file" <<<"$2"; then echo "$test_file"; fi
        done
        ;;
    esac
  done <<<"$2"
}

status=0
for manifest in crates/*/Cargo.toml; do
  crate=${manifest%/Cargo.toml}
  listed=$(cargo package --list --quiet --manifest-path "$manifest" --allow-dirty --offline --locked)
  # On Windows cargo lists each path with backslashes.
  listed=${listed//\\//}
  held=$(held_in "$crate" "$listed")
  if [ -n "$held" ]; then
    echo "$crate holds tests; exclude them in its Cargo.toml: ${held//$'\n'/ }" >&2
    status=1
  fi
done
exit $status
