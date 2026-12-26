# ADR-0030: Roj is open source and independent of anyone’s setup

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author’s dotfiles are private and Roj will be open source.

## Decision

Roj needs its own program, an installed Git and one host agent.
It reads no dotfiles.
Optional things (registered tools, collections, Kun’s notes, the Infinitary bridge, a memory repository) are found at run time and skipped with one line when absent.
The repository is public under the MIT licence and names no private repository, machine or employer.
No gate check searches for such names, because that needs a list to keep; only review catches one.

## Alternatives considered

A dependency on the author’s setup.

## Consequences

Examples in the documents use invented names.

## Traces to

PRD DST-5, DST-6; sources N18, RU3.
