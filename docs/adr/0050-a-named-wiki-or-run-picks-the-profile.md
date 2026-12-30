# ADR-0050: a named wiki or run picks the profile when nothing sets one

Status: written 29 December 2026; in effect once it merges.
It adds to [ADR-0014](0014-profiles-and-journal.md) and [ADR-0047](0047-own-documentation-by-section.md), and changes neither's separation.

## Context

A computer that keeps its wiki or its runs under `work` may set no profile at all.
There, `roj wiki read notes:ops/login.md` looked in the profile `default`, found nothing and offered to add the wiki again.
A run was refused in the same way.
The name already said which profile was meant, and the person had to say it a second time.

## Decision

When.

- Only when nothing sets a profile: no `--profile`, no `ROJ_PROFILE`, and no `profile` in the project's or the computer's `roj.toml`.
- Only for a command that names one wiki or one run: `roj wiki read`, `update <name>`, `remove`, `lines next <name>`, `lines save` and, since [ADR-0054](0054-a-request-names-the-wiki-to-search.md), `search --wiki <name>`; `roj load --run`, `roj run --run`, `roj ledger step`, `roj done` and `roj handoff record --run`.
- A profile that is set always wins.
  Its error says which profile has the name, and never switches to it.

What happens.

| Profiles that have the name | The command |
| --- | --- |
| One | works in it, and says `profile: work (from wiki notes)` or `(from run <id>)` |
| Several | is a `conflict`, exit `4`, with the whole command for each |
| None | fails as before, with a next step that fits the command |

- A wiki belongs to the profiles that name it.
  Only `roj wiki search --wiki` also takes the other names a request can use, when no profile has a wiki called just that ([ADR-0054](0054-a-request-names-the-wiki-to-search.md)).
  A run belongs to the profile its ledger names, and without a ledger to the profile whose journal has it.
  `roj run` also takes a run that another computer began in a synced journal, as it does with a profile set.
- Looking writes nothing, on this computer or in a shared store.
- An answer names profiles, and never the wikis or runs another profile has.
- The choice is made in one place, before the command starts; each command then works as if that profile had been set, and keeps its own refusals.

What stays as it is.

- `roj route`, `roj wiki search` without `--wiki`, `list` and `add`, and `update` with no name work in the current profile, `default` when none is set.
  They name no wiki or run, so any choice would be a guess, and a search across profiles would mix them.
- `roj ledger show`, `page`, `approve`, `state`, `revise` and `design` always found a ledger from any profile; now their answers name its profile.
- `roj check --run` and `roj mcp`.

## Alternatives considered

- Keep refusing and only improve the hint: safe, but the person types what the name already said.
- Let the named wiki or run win over a profile that is set: a project set to `personal` would write to the work journal without anyone choosing it.
- Take the current profile, `default`, when several have the name: which of two wikis was read would depend on a setting nobody made.

## Consequences

- The profile is shown in the answer, not before it: `roj done` records first and then names the journal it wrote to.
- A second profile that takes the same wiki name turns a working command into a conflict that lists both commands.
- `roj wiki lines save` takes pages of several wikis, so it picks a profile for each; a wiki that two profiles have refuses only its own lines.

The rule that a run is recorded only in the profile that planned it is proved with no profile set too: `proofs/Rules/R11.lean`, its cases in `proofs/cases/R11.txt`, and `crates/roj-core/src/commands/run_words_stay_apart.rs`; `wikis_stay_apart.rs` beside it checks the same for wikis.

## Traces to

PRD MEM-2, RTE-6.
