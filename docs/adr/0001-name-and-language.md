# ADR-0001: The name is Roj and the engine is written in Rust from nothing

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The first plan carried an earlier Go program forward under its own name. The author then asked for a new project with a new name, built in Rust, and Roj is the only product name from then on. The earlier Go program is the old tool, in `rojcarranza/cali`.

## Decision

The product, the program and the slash command are `roj`, in a new public repository. The engine is Rust, written from nothing. The old tool keeps its own name and repository and is the behaviour reference: its approved test cases become fixtures. The old tool is named in these documents only by its repository.

## Alternatives considered

Carry the Go engine over (23,626 lines with tests) and add routing to it; build on `npx skills`; keep the old name. Names offered and set aside: Muster, Quartermaster, Matey, Maren, Tala, Kasama.

## Consequences

Nothing carries over, so everything the old tool proved is proven again, with fixtures to help. A name check on 10 December 2026 found no repository named `roj` in the author’s account, the crate free on crates.io, free on Homebrew, taken on npm by a 2018 package with no description, and taken on PyPI by a FreeBSD jail tool that installs a `roj` command. Trademarks, domains and app stores were not checked. Rust costs agents more fixing cycles; Roj keeps its types plain.

## Traces to

PRD NAM-1, DST-1; sources N3, N15, T3.
