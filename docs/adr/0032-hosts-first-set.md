# ADR-0032: Hosts are entries; the first set is documented, the rest are untested

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The user works through terminal agents, Claude Desktop, VS Code Copilot agent mode, Copilot Chat and JetBrains, and the list will grow.

## Decision

A host is one entry in `roj setup`: a folder to write the skill to, or the MCP mode.
A skill, not a prompt file, gives `/roj` in the default Copilot harness with neither MCP nor Copilot CLI.
Hosts marked untested are not promised until a test shows them working; the table in the architecture's chapter 10 says which have one.

## Alternatives considered

Prompt files; per-host plugins.

## Consequences

A company policy that blocks personal skills would leave only a plugin.

## Traces to

PRD HST-1 to HST-3; sources T5, N13, G5.
