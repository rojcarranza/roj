# ADR-0025: Tests run the real program; every test names its intent; the gate has no AI step

Status: written 11 December 2026 with the first documents; revised 25 December 2026 when the macOS job left pull requests.

## Context

The author trusts tests a person gave authority and end-to-end tests over unit tests.

## Decision

`assert_cmd`, `insta` and `tempfile` run the real program in a scratch `ROJ_HOME`; `cargo-nextest` runs them; `clippy`, `rustfmt` and `cargo-deny` gate style, lints, licences and advisories.
The old tool’s approved cases are fixtures.
Each test names the intent it checks.
The gate runs on Linux and Windows for a pull request, and also on macOS for a push to `main`.
Before every merge, `scripts/mac-check.sh` runs the macOS job's steps on an own Mac.

## Alternatives considered

Unit tests alone; mocks of Git.

## Consequences

A longer gate on three systems, and a run on an own Mac before each merge.

## Traces to

PRD DST-7; spec chapter 9.
