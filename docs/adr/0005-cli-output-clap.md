# ADR-0005: One typed result per command; `clap` parses; three output formats

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The command line, the MCP mode and the agent output must give the same answers.
Agents read compact output better than decorated text.

## Decision

`clap` 4.6 with derive parses arguments.
Each command returns one typed result from `roj-core`; the `roj` program prints it as `text`, `json` or `agent`.
The agent format is compact `key: value` lines ending in `next:`.
It adds about 596 KiB and 1 ms over no parser, and 53,601 crates depend on it.

## Alternatives considered

`lexopt`, a much smaller parser; hand-written parsing.

## Consequences

Every command needs three printers, kept equal by tests over the typed value.

## Traces to

Spec chapters 6 and 7; sources N7, N24.
