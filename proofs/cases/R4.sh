#!/bin/sh
# Replays on the shipped program the order R4.broken.cfg prints, and those of the four other repairs the spec can take out alone.
# The tool leaves a mark file when it starts, so a start at a version nobody allowed is seen.
[ -n "${ROJ_CASES_ALONE:-}" ] || exec perl proofs/cases/alone.pl sh "$0" "$@" # alone.pl says why
log="${TMPDIR:-/tmp}/r4.$$"
trap 'rm -f "$log"' EXIT
cargo test --quiet --locked -p roj --test cli -- --exact \
  script_versions::an_update_undone_while_the_entry_is_read_starts_nothing \
  script_versions::a_version_shown_with_the_text_of_another_one_allows_neither \
  run::a_script_runs_only_at_the_version_that_was_allowed \
  run::an_update_while_a_script_starts_does_not_change_the_script_that_runs \
  run::an_update_between_the_early_check_and_the_copy_starts_nothing \
  tools::an_allow_given_with_the_version_read_refuses_a_script_that_has_changed_since \
  tools::update_undo_puts_the_allows_back_as_they_were_before_the_update >"$log" 2>&1 || {
    cat "$log"; exit 1
  }
grep -q '7 passed' "$log" || {
  cat "$log"; exit 1
}
