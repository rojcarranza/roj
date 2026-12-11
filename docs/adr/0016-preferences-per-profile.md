# ADR-0016: Preferences resolve in a fixed order, and a profile can carry its own

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author wants a different brainstorm skill at work than elsewhere.

## Decision

For each job the order is: the project’s own file, the profile, the general pick, the starter pack. A profile’s `[profiles.<name>.prefer]` replaces the general pick only while that profile is current. A skill registered only at work can be named only there. `roj doctor` names a preferred skill that is not registered on this machine.

## Alternatives considered

One global pick; per-project picks only.

## Consequences

Another file section to understand; `doctor` makes missing picks visible.

## Traces to

PRD RTE-3; sources N23.
