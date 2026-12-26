# ADR-0023: MCP mode uses `rmcp` and starts an async runtime only for `roj mcp`

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Hosts with no terminal, such as Claude Desktop’s chat tab, need another way in.
An employer may not allow MCP, so it is never the base path.

## Decision

`rmcp` 3.13 serves four tools, `route`, `load`, `done` and `run`, over standard input and output, reusing the typed results.
A current-thread `tokio` runtime starts only for this command.
Roj connects to no other MCP server.

## Alternatives considered

The protocol by hand; no MCP.

## Consequences

The size cost of `rmcp` plus `tokio` is the largest unknown.
Claude Desktop's chat tab accepts a local MCP server: tried on 26 December 2026 (architecture, chapter 10).

## Traces to

PRD TUL-4, ORC-6; sources N24, T5.
