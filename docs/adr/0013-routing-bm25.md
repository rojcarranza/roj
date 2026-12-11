# ADR-0013: Routing is a short, offline text ranking with history, never a forced pick

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

A published test sent 17 of 32 unrelated prompts to a skill when every skill was scored on every prompt.
Another found skills uninvoked in 56% of cases.

## Decision

`roj route` ranks every registered skill and tool by BM25 (`bm25` 2.3, the crate Codex uses for tool search) over name, description and job, then lifts skills used in this project in the current profile, weighing the outcome (done lifts most, partial less, dropped lowers), and skills the manifest prefers.
At most five candidates with reasons; `none_fits` is a valid answer; the agent chooses.

## Alternatives considered

Embeddings or a model; a hand-written ranker; load everything.

## Consequences

Plain text match cannot read meaning; the agent decides.
The journal feeds the pick, which no manager read does.

## Traces to

PRD RTE-1, RTE-2, ORC-3, ORC-4; source G3.
