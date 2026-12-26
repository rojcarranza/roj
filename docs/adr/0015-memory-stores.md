# ADR-0015: Three memory stores, chosen per profile: local, sync, project

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author chose a private repository for personal use, and wrote that Roj will be open source, so the other answers must be options as well.

## Decision

Each profile names a store. `local` (default for a new user): the machine’s data folder, nothing leaves it. `sync`: a private Git repository the user names, using the machine’s Git and sign-in, with one shard file per machine so Git never conflicts on ordinary writes (`roj forget` keeps the one-writer rule: it runs `roj sync`'s steps first under this machine's journal lock, records a forget rule in this machine's own rule file, removes the covered runs from this machine's shard only and pushes, retrying once after another pull and never resetting the clone; every other machine drops its covered lines from its own shard at its next sync, and readers skip covered runs at once; the repository's Git history keeps the removed lines) and a reader keeps the latest snapshot of each run. `project`: `.roj/journal.jsonl` in the project, with `.roj/.gitattributes` (`journal.jsonl merge=union` and `forget.jsonl merge=union`, the project's forget rules) so branches that both append do not conflict.
Sync is per profile and never on by default; Roj creates no hosted repository: the user's click comes first and the repository is created once, outside the product.

## Alternatives considered

Local only; a hosted service; one shared file merged by Git.

## Consequences

A project store shares needs with everyone who reads the repository.
So it takes only the runs its own project planned: a command that would record another project's run there is refused, and names the folder to use (added 26 December 2026).
Recording such a run in its own project's journal instead was the other choice; the line could then land, unseen, in a repository the person is not working in.
Two machines syncing one journal is built: each writes only its own shard, and an end-to-end test syncs two scratch homes through one repository.
Sync carries the journal and the notes; it does not sync `roj.toml`.

## Traces to

PRD MEM-3, MEM-4; sources N19, G5.
