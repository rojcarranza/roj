# ADR-0038: Adopting a folder records it against the nearest stored copy

Status: written 19 December 2026 with `roj add --adopt`.

## Context

A person can hold a copy of a skill that Roj did not write: a copy edited by hand in a host's skill folder, one the old tool installed, or a working copy in Roj's store that roj.toml no longer asks for, which Roj shows as `unmanaged`.
Registering the skill again writes upstream's copy, so their edits are lost, and `roj doctor --fix` removes an unmanaged copy after a backup.
The state table names `roj add --adopt <path>` as the way out for `unmanaged`, and the tech spec says it registers the folder "as edited against the nearest stored copy".
The base a working copy is recorded against matters later: `roj update` merges from it (ADR-0007), so a copy made from an older version but recorded against the newest one shows upstream's later changes as the person's own edits, and an update keeps the old text.

## Decision

- `--adopt <path>` takes one skill's folder, which must hold a `SKILL.md`.
  The skill is the one the call names, as `<source>/<skill>` or a single `--skill`, else the one named like the folder; it registers as `--skill` would.
- The folder's files become the working copy and the folder is left as it was.
  When the folder is the skill's own working copy in the store, it stays where it is.
- The nearest stored copy is the one with the fewest changed lines against the folder, among the store's untouched copies of that skill from any scope and upstream's copy at the commit being registered.
  Line endings alone are no change.
  Upstream's copy wins a tie.
- The working copy is recorded as written from that copy, so `roj list` shows `current` or `edited` against the registered commit, or `behind` or `edited-behind` against an older one, and `roj update` merges from it.
- A skill already registered is refused with `conflict`; adopting another folder over its working copy would lose what is there.
- A working copy already in the store stops a plain `roj add` of that skill with `state`, which names the adopt command that keeps it.
- The folder is never listed in the intent record as a path to delete, so a failure or a kill leaves it as it was (ADR-0037).

## Alternatives considered

The old tool's `--adopt` was a switch that took over every existing folder of the skills being added, as they were, against the pinned version.
Roj's working copies live in its store, so a folder elsewhere has to be named, and a pinned base gives an old copy the wrong base.
Searching the source's Git history for the nearest version would find a base for any copy, but a remote source is fetched one commit deep, and the spec asks for the nearest stored copy.
Moving the folder into the store instead of copying it would empty a host's skill folder that a person may still use.

## Consequences

An adopted copy taken from an older version is `behind` or `edited-behind` at once, and the next `roj update` brings the newer upstream changes in.
A copy whose nearest version was never stored on this machine is recorded against the registered commit, so upstream's changes since its true version show as edits, as they did before this record.
Comparing every stored copy of one skill reads each once; a skill has few.

## Traces to

PRD REG-4 and REG-12; tech spec chapter 3 and `roj add`; ADR-0007; ADR-0008; ADR-0037.
