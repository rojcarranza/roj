# ADR-0017: Roj registers and runs tools, through three checks, and is not an MCP client

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author wants Roj to run tools as well as skills, like MCP, including scripts from a tool collection or `chrome-devtools-axi` to drive a page, and invited a challenge.

## Decision

`roj tool add` registers a command and never installs it.
A collection can bring tools and scripts at a pinned commit. `roj run` starts a registered tool after three checks: the name is registered; a script was allowed at this exact version; a tool that acts outside the machine, or a step the plan marks so, has the run’s plan yes.
Arguments pass with no shell; output and exit code pass through unchanged.
Three limits: Roj is not an MCP client; a script waits for an allow per version; Roj cannot block a program the agent starts itself.

## Alternatives considered

Roj as an MCP client; install tools for the user; no tool support.

## Consequences

Roj starts other programs, which is new code to get right on three systems.
A tool with many calls gets one tools entry per run, and each call writes a new run snapshot with its count raised.
Kun’s notes favour agent-first command-line tools and mechanical guardrails and do not favour a required layer, so Roj’s skill uses `roj run` for the record and the check and it is never required.

## Traces to

PRD TUL-1 to TUL-6, ORC-6; sources N7, N24.
