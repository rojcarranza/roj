#!/bin/sh
# Replays the order R1.broken.cfg prints on the shipped program: a check that began before the stop ends after it.
cargo test --quiet --locked -p roj --test cli -- --exact \
  ledger_races::a_check_that_ends_after_the_user_stopped_the_run_leaves_it_stopped \
  ledger_races::a_run_dropped_while_its_check_runs_stays_stopped_in_the_ledger >"${TMPDIR:-/tmp}/r1.$$" 2>&1 || { cat "${TMPDIR:-/tmp}/r1.$$"; exit 1; }
grep -q '2 passed' "${TMPDIR:-/tmp}/r1.$$"
