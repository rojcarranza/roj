# ADR-0014: One journal per profile, keyed by project and host

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Work and personal projects use different hosts and must not rank each other’s skills; work project names should be able to stay on the work computer.

## Decision

A profile is a name (`work`, `personal`, or the user’s own).
Each has its own journal file.
Routing reads only the current profile’s journal. `roj history --profile` reads another; `--all` reads each. `roj forget --profile` removes one profile’s history.

## Alternatives considered

One journal with a profile column; separate installs per world.

## Consequences

History does not cross worlds, by design.
A run belongs to the profile that made its plan: a command that would record it with another profile current is refused, so its words stay in one journal (added 26 December 2026).
Where nothing sets a profile, such a command works in the profile that made the plan and names it ([ADR-0050](0050-a-named-wiki-or-run-picks-the-profile.md)).

## Traces to

PRD MEM-1, MEM-2; sources G5, N8.
