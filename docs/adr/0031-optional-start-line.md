# ADR-0031: The start line is optional and off by default

Status: written 11 December 2026 with the first documents; in effect once they merge.
[ADR-0059](0059-the-start-line-is-personal.md) says which files it goes to.

## Context

A host reads one instruction file at the start of each chat.
A sentence there makes the agent ask Roj unprompted, but it adds to every chat and competes with other always-on rules.

## Decision

`roj setup --start-line` writes one sentence; `--remove-start-line` removes it.
It is off by default.

## Alternatives considered

On by default; never.

## Consequences

Without it, Roj starts when the user types `/roj` or when the agent matches the skill’s description, which is not reliable.

## Traces to

PRD ADV-4; source N12.
