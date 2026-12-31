# ADR-0052: `roj load` prints the skill's text

Status: written 29 December 2026; in effect once it merges.
It extends [ADR-0003](0003-skills-loaded-by-path.md): a skill still stays in Roj's store and is copied into no app.

## Context

`roj load` printed where a skill is, and the agent opened the file in a request of its own.
An agent sends its whole chat again with every request, so that step costs far more than the skill's text.
In one recorded Copilot fix, replayed to count tokens, 4 of 27 requests only opened a skill file: 82,349 of 548,245 tokens.

## Decision

- `roj load` prints the path, the files and the run id as before, and then what `SKILL.md` says below its header.
  The header is left out: it says when to choose the skill, and the skill is chosen.
- A text over 24,000 characters is left out whole, and a line says so.
  Claude Code cuts a command's output at 30,000 characters, and a skill without its end is worse than one more request.
- The run id stands before the text, so an output that an app cuts still has it.
- The text is cleaned as all of Roj's output is: a control character, or one that reorders or hides text, is written out.
  A count of lines above it says where the skill's own words end.
- `--format json` carries the text as its author wrote it, with plain line ends.
- A skill's other files stay behind the path, and `next` says to open one only when the text names it.
- `roj mcp` keeps its own form: the whole file, cut at 32 KiB, because a chat there cannot open the path.

## Update, 31 December 2026: a text that calls another skill

Matt Pocock's skills call each other in words, and `grill-me` is nothing else: `Call the Skill tool with "grilling".` (issue #307).
The app's own Skill tool does not know a skill that only Roj holds, so an agent that got that line had nothing to follow.

- With a text of one line, `roj load` prints the called skills too, those of the same source that are registered, each once and named as called. One that is not registered is named, with the command that adds it.
- A longer text, such as that of `retro`, brings no other skill: it calls them at a step that may not come, and their texts would cost tokens on every load. The last line gives the command that loads them. In a real session without it, the agent left that step out.
- `roj try` fetches one skill, so its last line gives the `roj try` command for each one that skill calls.
- Only a call of the Skill tool counts. The `superpowers:<skill>` form needs no help: in two real sessions the agent turned it into `roj load superpowers/<skill>`.

Considered and not taken: a fixed table of such pairs in the program, because a newer commit of a collection can change them.

## Alternatives considered

- Cut a long text and print its start: an agent may follow it without noticing what is missing.
- Print the skill's other files too: most jobs need none of them.
- A flag that asks for the text: every agent needs it on every load, and one that forgets the flag pays for the request.
- One limit for all the skills of a load: a second skill's text would come or not depending on the first.

## Consequences

- Several long skills in one load can pass what an app shows of one command; the agent then reads that output from the file the app saved, which is one request, as before.
- A person who runs `roj load` in a terminal sees the whole text.
- A skill of more than 24,000 characters costs the extra request, as every skill did.
- Relative paths in a skill's text start at the printed path, not at the agent's folder.

The rules are checked on the code: `skill::tests` in `crates/roj-core/src/skill.rs` (every line below the header and no other), `crates/roj/tests/cli/load_text.rs` (the limit and the cleaning) and `proofs/cases/R12.sh` (a printed text reaches no journal, shared store or project).

## Traces to

PRD REG-11.
