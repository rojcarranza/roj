# ADR-0027: Failures are typed values; `thiserror`, `anyhow`, `tracing`

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

A conflict, a missing skill and a failed sign-in must print the same as a message, a JSON object and an MCP error.

## Decision

`thiserror` 2 defines typed errors with a kind in `roj-core`; `anyhow` wraps them at the edge; `tracing` logs when `ROJ_LOG` is set. Kinds: usage, not-registered, not-found, refused, conflict, network, git, io, parse, state, internal. Exit codes 0 to 5.

## Alternatives considered

Strings; one error enum without kinds.

## Consequences

Kinds are public and changing them is a breaking change.

## Traces to

Spec chapter 6.
