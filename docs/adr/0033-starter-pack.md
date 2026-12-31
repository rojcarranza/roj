# ADR-0033: A starter pack of twenty skills, one per job

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Whole collections give three skills for tests-first and three for debugging, so routing sees near-duplicates.

## Decision

`roj starter` registers one skill per job (nineteen at first, twenty since the update of 31 December 2026), pinned and loaded on demand, each fetched from its own repository with the runner-up named in the architecture.
Roj’s own `roj` skill and crew file come with every install.

## Update, 17 December 2026

`roj starter` registers the pack: each collection is fetched at the commit the program carries, so the same release gives the same skills, and recorded with no ref, so it follows its default branch.
The review pick is `ponytail-review`, registered from its source as it is; the comparison with `code-review-and-quality` on three real changes is in [review-comparison.md](../review-comparison.md).
A newer commit reaches a person only through `roj update`.

## Update, 29 December 2026

`roj starter` and `roj init` also register the whole of Roj's own collection, [rojcarranza/skills](https://github.com/rojcarranza/skills), under the short name `roj` (issue #224).
People who install Roj should have those skills without a second install, and the collection should have one home.

- Roj holds the address and nothing else: no commit, skill name or count, so a skill added there needs no change or release here.
  A new computer gets the newest commit of its main branch.
- It is registered without the trust question, also when the other collections are refused or nobody can answer.
  The person who installs Roj already runs code from the same owner, so installing it is the yes.
  Setup prints the collection's licence, scripts and size at every run.
- Setup follows it, so its later changes arrive at the next `/roj` ([ADR-0045](0045-follow-and-run-named-skills.md)).
- A repository a computer already has keeps its name there.
  Without that rule a computer that had this one under another name listed every skill twice, and `/roj <skill>` asked which one was meant.
- A built-in short name wins over a folder of the same name, since setup registers `roj` without a question in whatever folder it runs.

The pack's other collections keep their pinned commits and their question.
Considered and not taken: a pinned commit and a skill list as the other collections have, because each change to a skill would then need a release of Roj; and leaving later changes to `roj update`, because the owner chose that everyone has the newest.
The cost: what is merged to that repository's main branch reaches every computer that follows it.

## Update, 31 December 2026

The pack also takes Ponytail's coding skill, `ponytail/ponytail`, for a new job, `simplify` (issue #300).
Until now it was left out, because a second always-on rule set would compete with `/roj`.
In eight real sessions that changed code nobody got it, though the owner expects lean code on every change.

- It is a step, not an always-on rule: the feature, bug and refactor playbooks have it once the code is written tests first, before the review, and a small bug or feature loads it right after the tests-first skill.
  Its hooks and status band still never come.
- Tests first keeps its place: that skill is loaded first, and Ponytail's allowance that a trivial change needs no test does not undo it.
- A `[prefer]` line for `simplify` names another skill for it.
- Without a registered skill for it, a small change loads no guess from text: a wrong second skill costs more than none.

Considered and not taken: only when the user names it, and only for reviews and cleanups, because both leave new code as it is.
The cost is one more skill's text on each code change.

## Alternatives considered

Whole collections (69 skills); nothing but short names.

## Consequences

Breadth only after the user adds a whole collection.
Roj's own collection is the exception.
Popular skills should prove their worth, so piece 10 compares the review picks before the pack is fixed.

## Traces to

PRD BLT-1; sources T6, D3.
