# ADR-0033: A starter pack of nineteen skills, one per job

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Whole collections give three skills for tests-first and three for debugging, so routing sees near-duplicates.

## Decision

First run registers one skill per job (nineteen), pinned and loaded on demand, each fetched from its own repository with the runner-up named in the architecture.
Roj’s own `roj` skill and crew file come with every install.

## Alternatives considered

Whole collections (69 skills); nothing but short names.

## Consequences

Breadth only after the user adds a whole collection.
Popular skills should prove their worth, so piece 10 compares the review picks before the pack is fixed.

## Traces to

PRD BLT-1; sources T6, D3.
