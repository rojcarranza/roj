# ADR-0018: Ask Kun now; the user’s own four notes files later, in the root of the memory place

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author wants advice patterned on Kun’s published notes, and eventually their own opinions, tools, entry and voice files.

## Decision

Now: `roj add kun` registers his repository at a pinned commit; the skill adds "Kun’s take" to the plan with each point’s heading, evidence link and date, apart from Roj’s recommendation.
Piece 11 (built): `ENTRY.md`, `OPINIONS.md`, `TOOLS.md` and `VOICE.md` sit in the root of the place a profile’s memory is kept, beside its `CLAUDE.md` or `AGENTS.md`, with no notes folder. `roj learn` proposes lines from the journal and nothing is written without a yes.
Roj overwrites no file it did not write: it marks its own files with a first line and stops before writing when a file of that name lacks it.
The pointer line goes only into a sync repository's instruction file; the first profile to write in a project store owns its notes and another profile is refused; a learned line names a count and the newest five run ids.
`roj advise` lists the user's own lines first and Kun's notes after; `VOICE.md` is never read for advice.

## Alternatives considered

Copy his notes into Roj; a notes folder; wait for notes before any advice.

## Consequences

His repository has no licence, so Roj only points at it.
His refresh job is unpublished, so `roj learn` is Roj’s own design.
"Root" is read as the top folder of the memory place; a different meaning would change the placement.

## Traces to

PRD ADV-1 to ADV-3; sources N10, N22.
