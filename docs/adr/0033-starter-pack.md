# ADR-0033: A starter pack of nineteen skills, one per job

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Whole collections give three skills for tests-first and three for debugging, so routing sees near-duplicates.

## Decision

`roj starter` registers one skill per job (nineteen), pinned and loaded on demand, each fetched from its own repository with the runner-up named in the architecture.
Roj’s own `roj` skill and crew file come with every install.

## Update, 17 December 2026

`roj starter` registers the pack: each collection is fetched at the commit the program carries, so the same release gives the same skills, and recorded with no ref, so it follows its default branch.
The review pick is `ponytail-review`, registered from its source as it is; the comparison with `code-review-and-quality` on three real changes is in [review-comparison.md](../review-comparison.md).
A newer commit reaches a person only through `roj update`.

## Alternatives considered

Whole collections (69 skills); nothing but short names.

## Consequences

Breadth only after the user adds a whole collection.
Popular skills should prove their worth, so piece 10 compares the review picks before the pack is fixed.

## Traces to

PRD BLT-1; sources T6, D3.
