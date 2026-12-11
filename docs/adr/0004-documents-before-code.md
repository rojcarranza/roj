# ADR-0004: Documents first, then separate pieces, with a go signal between

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author’s rule: no implementation before the architecture, specs, flows, PRD and their go signal.

## Decision

This repository first holds the PRD, architecture, tech spec, flows, vision and these records.
Merging them is the go signal.
The build is eleven pieces, each ending in something that can be checked alone, and pieces 3 to 11 wait for the merged documents.
Voice has a plan of its own, filed after piece 10.

## Alternatives considered

One large change; a prototype first.

## Consequences

The documents can be wrong where nothing was built or measured; each gap is listed as not verified and the piece that closes it is named.

## Traces to

PRD DOC-1, DOC-2; sources RU1, RU2, N26.
