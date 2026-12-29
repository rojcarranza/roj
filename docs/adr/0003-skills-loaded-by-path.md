# ADR-0003: Skills are loaded by path from a store; hosts list only the Roj skill

Status: written 11 December 2026 with the first documents; in effect once they merge.
[ADR-0052](0052-load-prints-the-skills-text.md) extends it: `roj load` also prints the skill's text.
[ADR-0051](0051-a-small-model-looks-up-the-wiki.md) adds the wiki helper's files to those Roj writes to a host's folders.

## Context

Copying every registered skill into each host’s folders adds each to every chat’s context and needs an editor restart after a change.

## Decision

A chosen skill is read from Roj’s store by path.
Only Roj's own files are written to a host’s folders: the `roj` skill with the files beside it, the crew agent file, the wiki helper's agent file and, in Claude Code, the `roj-wiki` skill, which only the person can start.
`roj load` prints the path and the skill's text; the agent opens another of its files only when the text names one.
A few skills rely on a host’s own skill loader; `roj show` flags them.

## Alternatives considered

Install each skill into each host’s skill folders, as the old tool does for always-loaded skills; link skills into host folders.

## Consequences

A skill that needs the host’s loader features does not work by path.
Reading by path also works where a host has no skill folder.
No restart is needed after an add.

## Traces to

PRD REG-11; sources G1, G2.
