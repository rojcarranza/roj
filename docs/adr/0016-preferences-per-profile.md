# ADR-0016: Preferences resolve in a fixed order, and a profile can carry its own

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author wants a different brainstorm skill at work than elsewhere.

## Decision

For each job the order is: the project’s own file, the profile, the general pick, the starter pack.
A profile’s `[profiles.<name>.prefer]` replaces the general pick only while that profile is current.
A skill registered only at work can be named only there. `roj doctor` names a preferred skill that is not registered on this machine.

## Update, 26 December 2026

With no preference for its job, a step of a playbook now takes the starter pack's skill; until now `roj route` left the pack out of the order and guessed from the skills' text.
A registered skill with the job's own name, such as `plan`, comes after the preferences and before the starter pack, so a person's own skill still takes its step.
A guess from text is left for a job whose starter skill is not registered.
A followed source's skill still takes a step only by preference or by name ([ADR-0045](0045-follow-and-run-named-skills.md)), also when that source is one of the pack's.

## Update, 31 December 2026

A skill with the name of the starter pack's skill, from another source, comes right after the pack's own, and a step filled by a guess from text now says so ([ADR-0058](0058-a-stand-in-is-said.md)).

## Alternatives considered

One global pick; per-project picks only.

## Consequences

Another file section to understand; `doctor` makes missing picks visible.

## Traces to

PRD RTE-3; sources N23.
