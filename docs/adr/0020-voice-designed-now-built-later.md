# ADR-0020: Voice is a separate listener in its own workspace

Status: written 11 December 2026; revised 19 December 2026 when the listener was built.

## Context

The author asked for a companion with a voice mode and later a wake word, and answered decision 4 with the proposed default: design voice now, build it after the first release.
The first version of this record said the listener would be a second program in the same Cargo workspace, sharing `roj-core`.
That line was a design proposal, not an answer from the author.
A trial build showed it does not hold.
In the root workspace the speech crates failed the root `cargo deny` in ten ways: the `cpal` ban, eight licences that arrive through the speech library's build-time download crates, and one wildcard.
The speech library also downloads a 173 MB native archive while building, and `roj-core` went unused.

## Decision

The listener, `roj-voice`, is its own Cargo workspace in `voice/`, with its own lock file, `deny.toml` and gate job on a Mac.
It links no `roj` crate and shares no library with `roj`, and `roj` links no speech crate.
The root gate, the release files and the root `deny.toml` are unchanged.
The thinking is the user's own Claude Code, started by the listener; `roj` itself starts no model.
The wake word was tested before it was fixed: the default is "First Mate" (docs/voice.md holds the numbers), and the phrase is a setting.
At work, voice stays dictation into Copilot Chat; the listener is Mac only.

## Alternatives considered

The same workspace sharing `roj-core` (above: it fails the root dependency gate and ties the root build to a native download).
Voice through each host's own voice feature only (no wake name; at work it is dictation anyway).
"Captain" and "Hey Captain" as wake words ("Captain" woke 94 times in 21.25 hours of speech; "Hey Captain" never, but the author is the captain and chose First Mate as the call to the listener).

## Consequences

Two lock files and two gates to keep green; the cost is a separate CI job that runs on macOS only.
The listener duplicates no rule of `roj`: it calls `roj` through the agent, as any host does, with `ROJ_HOST=voice` so the journal names the host.
The terms for scripted use of a plan sign-in changed three times in 2026; the listener uses the unmodified `claude` program, signed in as the user, and never `--bare`.

## Traces to

PRD VOI-1 to VOI-3; sources N5, N14, D4.
