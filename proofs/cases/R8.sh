#!/bin/sh
# Replays the order R8.broken.cfg prints on the shipped code: a person's file made between setup's look and its write.
# The other tests hold a person's file that is there before, their linked files, and their own notes.
[ -n "${ROJ_CASES_ALONE:-}" ] || exec perl proofs/cases/alone.pl sh "$0" "$@" # alone.pl says why
cargo test --quiet --locked -p roj-core --lib -- --exact \
  commands::setup::tests::a_file_a_person_makes_after_the_plan_is_kept \
  commands::setup::tests::a_file_listed_after_the_plan_stays_in_opencodes_list \
  commands::setup::tests::an_edit_made_after_the_plan_survives_the_start_line_write \
  commands::setup::tests::an_entry_added_after_the_plan_survives_the_mcp_config_write >"${TMPDIR:-/tmp}/r8.$$" 2>&1 || {
    cat "${TMPDIR:-/tmp}/r8.$$"; exit 1
  }
grep -q '4 passed' "${TMPDIR:-/tmp}/r8.$$"
cargo test --quiet --locked -p roj --test cli -- --exact \
  hosts::a_skill_file_roj_did_not_write_stops_setup_with_nothing_changed \
  hosts::a_wiki_helper_roj_did_not_write_stops_setup_with_nothing_changed \
  hosts::a_call_roj_skill_roj_did_not_write_stops_setup_with_nothing_changed \
  hosts::an_mcp_host_gets_a_roj_entry_and_keeps_the_rest_of_its_config \
  hosts::an_mcp_config_that_is_not_json_stops_setup_with_nothing_changed \
  init::a_skill_file_roj_did_not_write_is_kept_and_the_rest_of_init_still_runs \
  notes::a_file_roj_did_not_write_is_left_untouched_and_nothing_else_is_written \
  notes::the_first_profile_to_write_in_a_project_store_owns_the_notes_and_the_other_is_refused \
  notes::a_sync_profile_keeps_its_notes_in_the_repository_root_and_two_machines_keep_both_lines \
  notes::after_a_sync_conflict_a_line_the_other_machine_deleted_stays_deleted >"${TMPDIR:-/tmp}/r8.$$" 2>&1 || {
    cat "${TMPDIR:-/tmp}/r8.$$"; exit 1
  }
grep -q '10 passed' "${TMPDIR:-/tmp}/r8.$$"
