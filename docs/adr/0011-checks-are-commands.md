# ADR-0011: Tests, formatting and linting are commands, not skills

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author asked whether tests, formatting and linting belong in Roj, and for inspiration from Ponytail for review.

## Decision

Each project lists its own commands under `[checks]` in `roj.toml`; `roj check` runs them, saves the output as proof and stops the run on a failure. Writing tests first and review stay skills. Ponytail’s review skill is the starter pack’s review pick, registered from source as it is; Addy Osmani’s is the runner-up, compared in piece 10.

## Alternatives considered

Skills for formatting and linting; a Roj-owned gate.

## Consequences

A formatter gives the same answer every time and costs no tokens. A project’s own gate is run by Roj, not replaced. Ponytail’s claim to find all planted problems rests on a picture caption, so the comparison runs before the pack is fixed.

## Traces to

PRD PLN-7, PLN-8; sources N11.
