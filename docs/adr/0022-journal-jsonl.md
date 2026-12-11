# ADR-0022: The journal is JSON Lines under the standard file lock

Status: accepted, 11 December 2026.

## Context

Two agents may write at the same time; lines only gain.

## Decision

`serde_json` writes one whole line under `std::fs::File::lock` (stable since Rust 1.89). A run writes a start line and an outcome line with the same id; readers take the latest per id. `roj forget` removes whole lines only.

## Alternatives considered

`fs4` for locking; SQLite.

## Consequences

Needs Rust 1.89 or later; the floor is 1.95.

## Traces to

PRD MEM-1; spec chapter 2.
