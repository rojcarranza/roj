# ADR-0008: One state per skill from one function and one table

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

In the old tool seven places derived a skill’s state (status, sync, update, remove, load, catalog, the agent hint) and disagreed. Two of its open issues came from this.

## Decision

One function in `roj-core::state` returns one of eight named states from four facts: the manifest line, the lock line, the version the working copy was written from and whether it was edited. Every command reads one state-by-command table. A test fails when a state has no way out.

## Alternatives considered

Per-command checks; derive state ad hoc.

## Consequences

Every new command must be added to the table; that is the point.

## Traces to

PRD REG-12; tech spec chapter 3; issues #80 and #85 of the old repository.
