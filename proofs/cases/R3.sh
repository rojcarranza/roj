#!/bin/sh
# Replays on the shipped program the order R3.broken.cfg prints: a save killed part-way leaves page text beside the run's file.
# The walk gives the commands themselves every order the spec allows without a kill inside a save.
[ -n "${ROJ_CASES_ALONE:-}" ] || exec perl proofs/cases/alone.pl sh "$0" "$@" # alone.pl says why
log="${TMPDIR:-/tmp}/r3.$$"
trap 'rm -f "$log"' EXIT
cargo test --quiet --locked -p roj --test cli -- --exact \
  lookup_orders::page_text_a_killed_save_left_is_gone_once_the_search_ends \
  lookup_orders::ending_a_search_removes_its_own_runs_left_copies_only >"$log" 2>&1 || {
    cat "$log"; exit 1
  }
grep -q '2 passed' "$log" || {
  cat "$log"; exit 1
}
cargo test --quiet --locked -p roj-core --lib -- --exact \
  commands::known_fix_waits::in_every_order_of_commands_the_search_waits_and_leaves_no_wiki_text >"$log" 2>&1 || {
    cat "$log"; exit 1
  }
grep -q '1 passed' "$log" || {
  cat "$log"; exit 1
}
