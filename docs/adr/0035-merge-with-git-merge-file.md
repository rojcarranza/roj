# ADR-0035: Updates merge with the installed `git merge-file`

Status: written 12 December 2026 with the update piece; supersedes the merge library of ADR-0007.

## Context

ADR-0007 picked `diffy` 0.5 for the three-way merge and kept `git merge-file` as the test oracle, to be compared on real skill edits before the update shipped.
The comparison ran every ordering of three consecutive versions of each Markdown file in a public skills repository: 1,134 merges.
`diffy` agreed with Git on 1,128.
On 4 it reported a conflict where Git merged cleanly.
On 2 it merged cleanly where Git reports a conflict, so it would have written a file Git does not stand behind, with no conflict to warn the user.
Roj already needs the installed Git to fetch (ADR-0012).

## Decision

- `roj update` merges each text file with `git merge-file -p` from the installed Git and reads only its exit code: `0` is clean, `1` to `127` counts conflicts.
- Git reads no configuration for the merge (no system or global file, no `GIT_*` variables), so a user's conflict style or line-ending settings cannot change the result.
- Line endings are made equal before the merge, and a merged file keeps the line endings of the user's copy.
- Roj decides per file before Git runs: an unedited file takes upstream, a file upstream left alone keeps the user's copy, and a binary file or a deletion against a change is a whole-file conflict.
- Where Git reports a conflict, or one side deleted a text file the other changed, a side that changed only line endings or trailing spaces gives way to the other side.
  The rule never runs before Git, so a trailing-space edit or an executable bit that merges cleanly is kept.
- `--resolve mine` or `--resolve theirs` passes `--ours` or `--theirs` to Git for the conflicting places only.
- ADR-0007's rule stands: a conflict writes nothing for that skill and names the file.

## Alternatives considered

`diffy` 0.5, as ADR-0007 planned: no process per file, but it disagreed with Git on 6 of 1,134 real merges and merged 2 that Git calls conflicts.
`git merge-tree` on a temporary repository: whole trees at once, but it needs a repository and objects for every update.

## Consequences

A merge needs Git on the path, which fetching already needs.
Each merged file costs one short Git process; files that only one side changed never start one.
The oracle test compares Roj with Git on the same real edits, so it checks what Roj adds around Git: the file plan, line endings and writing nothing on a conflict.
`diffy` is not a dependency.

## Traces to

PRD REG-4; ADR-0007; ADR-0012.
