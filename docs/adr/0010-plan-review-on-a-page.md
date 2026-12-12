# ADR-0010: Plan review on a page uses a registered tool, not a built-in viewer

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The user wants to review a plan or design on a page with `lavish-axi` and have their notes come back.

## Decision

At the plan step the user can answer `page`. `roj ledger page` writes one HTML file beside the ledger and the skill opens it with `lavish-axi`, a tool registered with `roj tool add` and named under `[plan]`.
Where the tool is missing, the plan stays in the chat.
The page is a view; the ledger is the record.
Only "go" starts the run.
Roj uses the tool’s local review and never publishes a page without asking.

## Alternatives considered

A viewer inside Roj; always chat-only.

## Consequences

One more optional tool; `lavish-axi` needs Node.
Whether it works inside VS Code Copilot at work is untested.

## Traces to

PRD PLN-6; sources N17, T2.
