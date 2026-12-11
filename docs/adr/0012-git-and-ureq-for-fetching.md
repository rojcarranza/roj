# ADR-0012: Fetch with the installed `git`; `ureq` for GitHub lookups

Status: accepted, 11 December 2026.

## Context

Roj must work behind a company proxy and with the sign-in a machine already has, and must verify what it fetches.

## Decision

Fetching a skill source runs the installed `git` for one pinned commit, which reuses the machine’s sign-in, proxy and certificates; Git checks every fetched file against the commit. GitHub API and archive calls use `ureq` 3.6 with the platform certificate verifier and no async runtime.

## Alternatives considered

`gix` (Git in Rust); a release archive over the same client for everything.

## Consequences

Git must be installed. Fetching one commit through a work proxy is not verified and is a five-minute test in piece 3.

## Traces to

Spec chapter 7; research of 10 December 2026.
