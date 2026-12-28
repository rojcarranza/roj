# ADR-0025: Tests run the real program; every test names its intent; the gate has no AI step

Status: written 11 December 2026 with the first documents; revised 25 December 2026 when the macOS job left pull requests, 26 December 2026 when it moved to an Intel runner, and 28 December 2026 when changes without program code stopped waiting for Windows and the Mac.

## Context

The author trusts tests a person gave authority and end-to-end tests over unit tests.

## Decision

`assert_cmd`, `insta` and `tempfile` run the real program in a scratch `ROJ_HOME`; `cargo-nextest` runs them; `clippy`, `rustfmt` and `cargo-deny` gate style, lints, licences and advisories.
The old tool’s approved cases are fixtures.
Each test names the intent it checks.
The gate runs on Linux and Windows for a pull request, and also on macOS for a push to `main`.
The macOS job asks for an Intel runner (`macos-26-intel`), because GitHub often has no Apple silicon runner and cancels the job after about 15 minutes, which failed the gate on `main` with nothing wrong in the code.
Before a merge, `scripts/mac-check.sh` runs the macOS job's steps on an own Mac, and GitHub requires the status it records.
A pull request that touches only files listed in `scripts/linux-only-change.sh` skips the Windows jobs and the own Mac: no test there reads those files, and waiting for both took 8 to 31 minutes.
The gate posts the Mac status for such a change; a skipped job of the same name would count as passed on every change.

## Alternatives considered

Unit tests alone; mocks of Git.
For the macOS job: letting it fail without failing the gate, which would hide a real macOS failure.

## Consequences

A longer gate on three systems, and a run on an own Mac before each merge that touches an unlisted file.
A test that starts to read a listed file must take that file off the list; until then a Windows or Mac fault in it shows only on `main`.
GitHub's gate tests macOS on Intel only; Apple silicon is tested by `scripts/mac-check.sh` when the own Mac has it.
The runner label must change when GitHub retires its Intel Macs.

## Traces to

PRD DST-7; spec chapter 9.
