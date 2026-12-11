# ADR-0006: Skill names carry their source

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The old tool refused a second skill with the same name: of the four collections the author named, Addy Osmani’s 26 skills were refused because `test-driven-development` came from Superpowers.

## Decision

A skill is `source/name`.
Two collections that ship the same name register side by side. `roj add` reports the overlap and names the preferred pick per job.
A manifest `[prefer]` table says which skill does each job.

## Alternatives considered

First wins; rename on clash; refuse as the old tool does.

## Consequences

Names are longer.
The short names in the index keep them readable.

## Traces to

PRD REG-2; sources G4, C1.
