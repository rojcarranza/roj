# ADR-0058: a skill that only stands in is said to be one

Status: written 31 December 2026; in effect since the change that wrote it merged.
It adds one place to the order of [ADR-0016](0016-preferences-per-profile.md) and changes none of the others.

## Context

A playbook's step whose own skill is not registered took the skill whose text shares most words with the job, or none, and only the JSON said so ([#301](https://github.com/rojcarranza/roj/issues/301)).
Where the question about Superpowers' scripts was answered with no, brainstorming, a bug and a feature all loaded Addy Osmani's skill for writing specs.
Agents took it for the real one and told nobody, and `roj doctor` listed no problem.
In the same way "use ponytail to add a discount field" ran without Ponytail wherever only its review skill was registered, which is all the starter pack brought before [#300](https://github.com/rojcarranza/roj/issues/300).

## Decision

- **A job has a skill of its own** when a registered skill is the preferred one for it or, with no preference line, is named like the job or like the starter pack's skill for it.
  A skill of the pack's name from another source, such as a fork, therefore comes before a guess from text.
  `checks` needs none ([ADR-0011](0011-checks-are-commands.md)).
- **Every other job of the playbook is said to miss its skill**, in the lines an agent reads and in the view for a person: which skill is not here, what stands in, and the command that adds it.
  The same rule decides for `roj route` and `roj doctor`, which lists the jobs of every playbook among its problems.
- **The stand-in stays the pick.** A guess is better than an empty step as long as nobody takes it for more.
  `roj add --prefer <job>=<skill>` makes it the person's own pick, and the notice ends.
- **The command adds the one skill**, `roj add <collection>/<skill>`, and not the whole pack again: it asks about no collection the person already refused.
- **A known collection the request names is said to be missing** when nothing or only a part of it is registered, unless its skill of the same name is here or a skill of it does the work already.
  The forms are those that name a skill ([ADR-0045](0045-follow-and-run-named-skills.md)), and `using` or `with` before it, `skills` or `collection` after it, its name as the opening of the request, and `<collection>/<skill>`.
- **`next:` says it first** where a skill it loads only stands in or a named collection is not all here.
  A smaller model takes that line as its order ([ADR-0053](0053-the-path-fits-the-size-of-the-job.md)) and the lines above it as background.
- **Both lines name the place to say it**: the plan, or the final answer to a small job.
  "First tell the user" was not enough in real sessions: a small job starts without a question, and the agent read the line, went on and never came back to it.

## Alternatives considered

- Leave a step empty instead of guessing: a person with skills of their own, and no starter pack, would lose every pick until they wrote a preference for each job.
- Name `roj starter --yes` as the command: it accepts the scripts of every collection in the pack, also of one the person said no to.
- Stop and ask before a stand-in is loaded: a small job runs without a question, and one sentence is enough to choose with.

## Consequences

- A computer with only skills of its own sees the notice until a preference names one for each job, once per job.
- A sentence such as "go through it with matt" names the collection `matt`; the agent reads the notice and can leave it out.
- A collection Roj does not know by a short name is never named as missing: it cannot tell the name from a word.

## Traces to

PRD RTE-1 and RTE-3; piece 6.
