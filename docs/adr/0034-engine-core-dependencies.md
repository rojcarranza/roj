# ADR-0034: The engine core keeps its dependencies few

Status: written 12 December 2026 with the engine core.

## Context

The engine core was built before the MCP, logging and routing pieces.
ADR-0026 names `junction` and `etcetera`, and ADR-0027 names `thiserror`, `anyhow` and `tracing`; the core needs none of them yet.

## Decision

- `roj-core` hashes with `sha2` (the lock's `sha256:` line) and canonicalises with `dunce`.
- The error type is a small hand-written `Error` with a kind, a message and a next step. `thiserror` and `anyhow` come back when a second layer needs them. `tracing` waits for the journal piece.
- Config and data folders come from `ROJ_HOME` or the platform defaults in `paths.rs`; `etcetera` is not used.
  Skills are copied, so `junction` is not used.

## Alternatives considered

Adding every crate the earlier ADRs name now, unused.

## Consequences

Each crate is added in the pull request that first needs it, and `cargo deny` checks it then.
ADR-0026 and ADR-0027 stay the plan; this ADR records what the core does today.
