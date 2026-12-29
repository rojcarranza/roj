#!/bin/sh
# Has the shipped program copy a space that holds every case, with stand-ins for the wiki's tool and gitleaks.
# The test also holds each answer against the one kept in R13.txt, which this check does not read.
[ -n "${ROJ_CASES_ALONE:-}" ] || exec perl proofs/cases/alone.pl sh "$0" "$@" # alone.pl says why
work=$(mktemp -d "${TMPDIR:-/tmp}/r13.XXXXXX") || exit 1
trap 'rm -rf "$work"' EXIT
cat >"$work/cases"
R13_CASES="$work/cases" R13_ANSWERS="$work/answers" cargo test --quiet --locked -p roj --test cli -- --exact \
  wiki_copy::restricted::the_program_copies_the_pages_the_proof_of_r13_says >"$work/log" 2>&1 || cat "$work/log" >&2
# A test that ran and disagrees still gives its answers, so the check can name the case that differs.
cat "$work/answers"
