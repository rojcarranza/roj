# ADR-0053: the path fits the size of the job

Status: written 29 December 2026; in effect once it merges.
It narrows [ADR-0002](0002-orchestrator-skill-over-engine.md) (the skill's length) and [ADR-0009](0009-plan-step-and-run-states.md) (when a small job gets a plan to approve).

## Context

An agent sends its whole chat again with every request, so the number of requests decides what a run costs.
In one recorded Copilot fix of two lines, 21 of 27 requests were Roj's plan, records, skill files and a subagent, not the fix.
Two more things showed in the same tests: the skill's text, about 3,500 tokens, was sent with each request, and `/roj` pushed a branch without asking when the user's own words said "then push it".

## Decision

- **A small job runs direct**: one skill (two for a code change since issue #300, see below), a one-line plan, no ledger, the project's checks.
  Small means at most two source files and their tests, inside the project.
  Every other job keeps the plan, the yes and the ledger.
  `roj route` says so in its `next:` line for a bug or a feature: a smaller model in Copilot took that line as its order, and planned a playbook for a one-file fix while the line named the playbook's first skill.
- **A subagent is for a step that reads or changes many files.**
  The `bug` playbook's `tdd` step no longer asks for one.
- **Commands that follow each other go on one command line**: approve, start and load after the yes; check and record at the end.
  Windows PowerShell 5 has no `&&`, so there `roj done` never shares a line with `roj check`: after `;` it would run after a failed check too.
- **The main text stays under 9,000 bytes**, and a test holds it.
  Ideas, notes and advice, the review page, tools and the handoff moved to files beside it, each read only when its line in the main text applies.
  The rules that never bend and the wiki section stay in the main text, because each must hold before an agent has opened any other file.
- **A push, an upload or a message waits for a yes** also when the user's own words asked for it and in a direct run.
  Words that ask for a job do not show what would go out and where; the question does.

## Update, 31 December 2026

A small bug or feature takes two skills, tests first and then the `simplify` job's, Ponytail's coding skill in the starter pack (issue #300, [ADR-0033](0033-starter-pack.md)).
Both load with one command, so the second adds no request, only its text.
Its text is about 900 tokens, sent again with each request that follows.
In the job set the four code jobs took 15% more tokens on average than the baseline of 29 December, two runs of each: from 3% less for one to 31% more for another.

## Alternatives considered

- A plan and a yes for small jobs too, in one chat: about 302,000 tokens in the replayed fix against 179,000 for the short path.
- New `roj` commands that do several steps at once: about 3% less than joining today's commands on one line, for a second way to do each step.
- Cutting the output of commands or the thinking of the model: others measured higher bills or more turns with it.

## Consequences

- The user approves no plan before a small change to the project; `ask = "always"` brings the question back.
- An agent judges the size before it starts. A job that turns out larger is planned as a playbook from there.
- A run that needs one of the moved parts pays one more request to read it.
- The text asks; it cannot force. [The job set](../../job-set/README.md) checks on real sessions that `/roj` still stops and asks, and what each job costs.

## Traces to

PRD ORC-2, ORC-5, TUL-5 and PLN-2.
