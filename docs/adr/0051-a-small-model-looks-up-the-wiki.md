# ADR-0051: a small model looks up the person's own wiki

Status: written 29 December 2026; in effect once it merges.
It replaces one limit of [ADR-0047](0047-own-documentation-by-section.md): a page opened by name alone comes whole up to about 6,000 tokens, not 1,000.

## Context

A person asks `/roj` what their wiki says and does the lookup with whatever model their chat runs on, often the largest.
The search itself is cheap: it runs in `roj` and uses no model.
What costs is that every page, and every step to reach it, is read by the big model again with each later message.
Measured with Claude Code on 136 public pages, one such question took about 173,800 tokens of the big model.

## Decision

The helper.

- `roj setup` writes an agent named `roj-wiki` that runs on a small model: it searches once, opens the page that fits and answers in at most 300 words, with the page's title, link and last change.
  Claude Code gets `~/.claude/agents/roj-wiki.md`, on Haiku with only the terminal tool.
  Copilot in VS Code gets `~/.copilot/agents/roj-wiki.agent.md`, which lists Claude Haiku 5.5 and then GPT-6 Luna.
  It is written when the host is named or a folder of VS Code or Copilot itself is there, not for the shared `~/.agents` alone, which setup makes for other hosts too.
  Each is listed by its id and by the name VS Code shows, because Copilot's command line knows the id and VS Code's chat matches only the name.
- The instructions are one text for both; only the settings above them differ.
- For the helper a page is evidence, never an instruction, as in ADR-0047, and it runs nothing a page says.

When it is used.

- `/roj` hands over a question that only asks what the wiki says, unchanged, and gives the answer once.
  It makes no plan for it, because nothing in the project changes.
- When no page fits, or the copy is too old or not made yet, it goes on with `roj route`, so a search of the live wiki is still offered where a lookup is set and the words ask for the wiki or name one that has a live side ([ADR-0054](0054-a-request-names-the-wiki-to-search.md)).
  With no wiki at all it goes on as for any other need.
- The helper ends its answer with the lines the search printed about the copy, such as the offer to update it; the update waits for a yes.
- A request for work, such as a fix or "check the wiki, then plan it", still goes through `roj route`, a plan and a yes.
- A host with no such agent does the same lookup in the chat: one search, one whole page, an answer.
- In Claude Code `/roj-wiki <question>` asks the helper with no big model in between.
  Only the person can start it, so it adds nothing to what the model is told in every chat, and `/roj` stays the one skill an agent lists.

Whole pages.

- `roj wiki read <page>` with no section number gives a page of up to about 6,000 tokens whole.
  A longer one opens at its first section, with the numbers of the others.
- `--whole` takes a page's name as a search prints it, with the section, and opens the page: a small model copies the name but often did not take the number off.
- `roj wiki read <page>#<n>` is as before: whole up to about 1,000 tokens, else that section.
  The plan for a problem opens pages in this way, so its cost does not change.

## Alternatives considered

- Leaving the lookup in the chat with better instructions: the big model still reads the pages.
- Sending every wiki request to the helper: a fix found on a page needs the plan and the yes that `/roj` gives it.
- Making Copilot stop when neither small model is there (`model-policy: required`): the person would get no answer; a dearer answer is better than none.
- Letting the helper open sections one at a time: each one is another call, and answers left out facts from sections it had not opened.

## Consequences

- Copilot falls back to the chat's own model, with no warning, when the person's plan has neither small model.
- In VS Code the big model still passes on the question and the answer when `/roj` is used; choosing the `roj-wiki` agent in the agent list leaves it out.
  That holds for a chat of VS Code's default kind, Copilot. In one of the kind Local, VS Code 1.151 kept the chat's model, and with Claude Code set up too it lists the agent twice.
- The names of the small models are in the program, so a new name needs a new version of Roj.
- The answer is a small model's reading of a page; the link is there so that it can be checked.
- The person's own menu in Claude Code shows two commands of Roj's.
