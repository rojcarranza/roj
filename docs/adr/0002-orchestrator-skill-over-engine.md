# ADR-0002: One orchestrator skill over an engine that calls no model

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The author wants to talk to one front door that chooses skills and tools, in the way Infinitary’s lead agent hands work to crewmates.
Hosts load every listed skill into every chat, and skills often do not trigger on their own.

## Decision

Roj is one short skill, `/roj`, over one program.
Judgment (classify, choose among candidates, write the plan, do the work) is the host agent’s.
Everything exact (pins, merges, rankings, consent checks, journal) is the program’s.
The program never calls a model and never needs the network to route.
The skill stays under 150 lines, and since [ADR-0053](0053-the-path-fits-the-size-of-the-job.md) under 9,000 bytes.

## Alternatives considered

A router program that decides and loads skills itself; many skills listed in each host; a plugin per host.

## Consequences

Behaviour that depends on the agent following the skill cannot be forced; recorded sessions test it.
Host-specific features are left to the host.
The always-on cost in every chat is one name and one description.

## Traces to

PRD ORC-1 to ORC-5; sources G1, G3, T5, N7.
