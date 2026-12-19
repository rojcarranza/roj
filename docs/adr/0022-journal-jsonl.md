# ADR-0022: The journal is JSON Lines under the standard file lock

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Two agents may write at the same time; lines only gain.

## Decision

`serde_json` writes one whole line under `std::fs::File::lock` (stable since Rust 1.89).
Every line is a full snapshot of its run with the run id and a `seq`; readers keep the highest `seq` per id.
Reading the latest snapshot and appending the next `seq` happen under the same lock. `roj forget` removes whole lines only; on a sync profile each machine removes lines only from its own shard, by applying the forget rules that `roj forget` pushed, and Git history keeps the removed lines.

## Alternatives considered

`fs4` for locking; SQLite.

## Consequences

Needs Rust 1.89 or later; the floor is 1.95.

## Traces to

PRD MEM-1; spec chapter 2.
