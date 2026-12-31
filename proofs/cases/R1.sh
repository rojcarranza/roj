#!/bin/sh
# Replays the order R1.broken.cfg prints on the shipped program: a check that began before the stop ends after it.
# The eight saves of one ledger at once fail without the ledger's file lock, which the replay cannot see.
[ -n "${ROJ_CASES_ALONE:-}" ] || exec perl proofs/cases/alone.pl sh "$0" "$@" # alone.pl says why
cargo test --quiet --locked -p roj --test cli -- --exact \
  ledger_races::a_check_that_ends_after_the_user_stopped_the_run_leaves_it_stopped \
  ledger_races::a_run_dropped_while_its_check_runs_stays_stopped_in_the_ledger \
  ledger_races::commands_changing_one_ledger_at_once_each_keep_their_change >"${TMPDIR:-/tmp}/r1.$$" 2>&1 || {
    cat "${TMPDIR:-/tmp}/r1.$$"; exit 1
  }
grep -q '3 passed' "${TMPDIR:-/tmp}/r1.$$"
