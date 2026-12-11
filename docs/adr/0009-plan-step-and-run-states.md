# ADR-0009: A plan step with the user’s yes, and named run states

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

A review note found the planning state missing before execution.
Multi-step work needs a state that outlives the chat.

## Decision

After the shortlist and before loading or running anything, the skill writes a plan.
A one-skill request that stays in the project gets a one-line plan and starts; a chain or crew run waits for a yes; a step that signs in, sends, pays or deletes always waits.
The setting `ask` (`never`, `chains`, `always`, default `chains`) moves only the first two.
The plan becomes the run ledger.
States: planned, approved, running, checking, done, and stopped with a reason.

## Alternatives considered

Act first and report; always ask.

## Consequences

The yes is a record the skill writes after the user says yes; Roj cannot hear the user. `[safety] approve = "tty"` makes Roj ask on the terminal.

## Traces to

PRD PLN-1 to PLN-4; sources N6, D1.
