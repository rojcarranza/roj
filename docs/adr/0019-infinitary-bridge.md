# ADR-0019: The Infinitary bridge uses commands that already exist

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author wants Roj and Infinitary to talk both ways, including from crew work.

## Decision

Chat to Infinitary: with a yes, `/roj` runs `infinitary-axi say` with the user’s words unchanged and returns the reply line.
Infinitary to Roj: crewmates reach the `roj` skill through the personal skills switch and the journal records host `infinitary`.
The handoff is off inside a crew task and where Infinitary is absent.

## Alternatives considered

A new service; a plugin on each side.

## Consequences

The command refuses a crew by design, so the handoff is one-way from the user’s own chats, and its last check is one handoff the user sends.
It rests on the command as documented for one app version.

## Traces to

PRD INF-1, INF-2; sources G1, N2.
