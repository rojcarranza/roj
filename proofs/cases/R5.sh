#!/bin/sh
# Replays the order R5.broken.cfg prints on the shipped program: two adds that both read the registry before either
# saves it. The other tests hold or kill one command at each point the spec lets it stop, beside another.
[ -n "${ROJ_CASES_ALONE:-}" ] || exec perl proofs/cases/alone.pl sh "$0" "$@" # alone.pl says why
cargo test --quiet --locked -p roj --test cli -- --exact \
  registry_race::two_adds_at_once_register_both_collections \
  registry_race::an_update_during_an_add_is_kept_and_can_be_undone \
  registry_race::a_removal_during_an_add_stays_removed \
  registry_race::an_update_undo_during_an_add_stays_undone \
  registry_race::a_killed_add_is_rolled_back_by_the_next_command \
  registry_race::a_killed_adopt_in_place_leaves_the_persons_copy \
  registry_race::a_killed_update_is_rolled_back_by_the_next_command \
  registry_race::a_killed_removal_and_its_undo_are_rolled_back_by_the_next_command \
  registry_race::a_killed_update_undo_is_rolled_back_by_the_next_command \
  registry_race::a_command_in_the_middle_of_its_writes_keeps_another_one_waiting \
  registry_race::an_add_whose_source_was_added_meanwhile_is_refused \
  registry_race::an_update_of_a_skill_removed_meanwhile_is_refused_and_the_removal_stays \
  registry_race::an_unused_removal_of_a_skill_removed_meanwhile_is_refused \
  follow::while_a_refresh_runs::a_collection_added_meanwhile_stays_registered \
  follow::while_a_refresh_runs::a_source_removed_meanwhile_stays_removed \
  follow::while_a_refresh_runs::a_source_unfollowed_meanwhile_is_not_changed \
  follow::while_a_refresh_runs::a_second_refresh_at_once_leaves_one_whole_result >"${TMPDIR:-/tmp}/r5.$$" 2>&1 || {
    cat "${TMPDIR:-/tmp}/r5.$$"; exit 1
  }
grep -q '17 passed' "${TMPDIR:-/tmp}/r5.$$"
