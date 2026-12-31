#!/bin/sh
# Replays on the shipped program the order R2.broken.cfg prints, and one for each of the four repairs the spec can take out alone; the test of a stored entry is about how a mark is read, which the spec leaves out.
# Each starts a real program, which leaves a mark file, so a start with no yes to the plan as it stands is seen.
[ -n "${ROJ_CASES_ALONE:-}" ] || exec perl proofs/cases/alone.pl sh "$0" "$@" # alone.pl says why
log="${TMPDIR:-/tmp}/r2.$$"
trap 'rm -f "$log"' EXIT
cargo test --quiet --locked -p roj --test cli -- --exact \
  outside_waits::a_plan_changed_or_stopped_while_an_outside_tool_starts_starts_nothing \
  outside_waits::no_further_check_of_an_outside_step_starts_once_the_run_is_stopped_or_replanned \
  outside_waits::a_step_changed_and_changed_back_asks_again \
  outside_waits::a_program_the_machine_marks_outside_waits_whatever_another_entry_says \
  outside_waits::a_program_only_a_collection_marks_waits_while_its_stored_entry_is_not_the_locked_one \
  outside_waits::a_yes_for_one_tool_does_not_start_another_of_the_same_short_name \
  outside_waits::a_short_name_in_the_plan_keeps_naming_the_tool_the_yes_was_for \
  outside_waits::a_check_that_starts_a_marked_tool_waits_for_the_yes_of_its_step \
  run::a_tool_that_acts_outside_runs_only_after_the_plan_and_its_step_have_a_yes \
  run::a_step_the_plan_marks_outside_waits_for_both_yeses_whatever_its_tool_says \
  run::a_step_added_after_the_yes_has_no_yes \
  mcp::run_refuses_a_step_the_plan_marks_outside_and_starts_nothing >"$log" 2>&1 || {
    cat "$log"; exit 1
  }
grep -q '12 passed' "$log" || {
  cat "$log"; exit 1
}
