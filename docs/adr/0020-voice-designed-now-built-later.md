# ADR-0020: Voice is designed now and built after the first release

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author asked for a companion with a voice mode and later a wake word, and answered decision 4 with the proposed default.

## Decision

The architecture holds a voice chapter. The skill answers to its spoken name from the first release through each host’s dictation. A listener is a second program, `roj-voice`, in the same workspace sharing `roj-core`, never linked into `roj`. The thinking is the user’s own agent. The wake word is tested ("Captain", "Hey Captain", "Okay Roj") before one is fixed. A voice plan is filed after the move from the old tool.

## Alternatives considered

Build voice in this plan; use each host’s own voice only.

## Consequences

No wake word and no spoken replies of its own in the first release. At work voice is dictation only. The terms for scripted use of a plan sign-in changed three times in 2026.

## Traces to

PRD VOI-1 to VOI-3; sources N5, N14, D4.
