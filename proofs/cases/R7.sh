#!/bin/sh
# Replays the order R7.broken.cfg prints on the shipped program: a yes from the setting for a handoff plan, then its step.
# Roj refuses only a handoff planned on a ledger; without one, the yes is the agent's duty (RojHandoff.tla).
# The others hold the yes of a step marked as acting outside, and that a crew sends no handoff. The voice listener's
# refusal is tested in its own workspace (.github/workflows/voice.yml).
[ -n "${ROJ_CASES_ALONE:-}" ] || exec perl proofs/cases/alone.pl sh "$0" "$@" # alone.pl says why
cargo test --quiet --locked -p roj --test cli -- --exact \
  ledger::a_handoff_starts_only_after_the_persons_own_yes_whatever_the_setting \
  ledger::a_step_that_acts_outside_the_machine_waits_for_its_own_yes_even_after_the_plan_is_approved \
  ledger::an_outside_step_cannot_reach_done_without_its_own_yes \
  infinitary::no_handoff_is_offered_in_a_crew_task_or_without_infinitary_axi >"${TMPDIR:-/tmp}/r7.$$" 2>&1 || {
    cat "${TMPDIR:-/tmp}/r7.$$"; exit 1
  }
grep -q '4 passed' "${TMPDIR:-/tmp}/r7.$$"
