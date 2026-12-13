# ADR-0007: Updates merge three ways against an untouched copy; a conflict writes nothing

Status: written 11 December 2026 with the first documents; in effect once they merge.
The merge library is superseded by [ADR-0035](0035-merge-with-git-merge-file.md), which merges with `git merge-file`; the rest stands.

## Context

A skill the user edited must survive an update.
Of the managers read, only one merges; `npx skills update` reinstalls and drops local edits.

## Decision

The store keeps an untouched copy of each skill as installed. `roj update` merges base, the user’s copy and the new upstream copy with `diffy` 0.5.
A clean result is written; a conflict writes nothing for that skill and names the file. `roj update --undo` restores the saved state. `git merge-file` is the test oracle.

## Alternatives considered

`git merge-file` as the implementation; reinstall over edits; keep edits as patches (as `skillfile` does).

## Consequences

The merge library has not been compared with Git on real skill edits; piece 4 does that before the update ships.
Piece 4 ran the comparison, and ADR-0035 records the result.

## Traces to

PRD REG-4; sources G2, G4.
