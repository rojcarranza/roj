# ADR-0046: a problem is looked up on the person's own wiki first

Status: written 26 December 2026; in effect once it merges.
[ADR-0047](0047-own-documentation-by-section.md) adds a search of a folder of pages the person keeps, which runs before this one.

## Context

Teams write down problems and their solutions on a wiki, and many of those fixes are nowhere else.
`/roj` started every problem by debugging it from nothing, although it can already run a registered command-line tool that searches such a wiki.

## Decision

Settings.

- `[lookup]` in the computer's `roj.toml` names a registered `tool`, the `kinds` of request that search first (problems, `bug`, unless told otherwise) and optional `spaces`.
  `[profiles.<name>.lookup]` replaces it whole, so a work wiki is searched only while the profile is work.
- A project's `roj.toml` cannot set one: it comes with a clone, and must not choose the tool a person's error text is given to.
- A value Roj cannot read is refused, never passed over.

The step.

- `roj route` puts a `known-fix` step first and searches nothing itself, so it stays offline (ADR-0013).
  A request that names a skill keeps that skill as its whole plan (ADR-0045) unless its words ask to check the wiki ([ADR-0054](0054-a-request-names-the-wiki-to-search.md) says which words do).
  With no lookup its answer is the same, byte for byte, and the playbook files do not change.
- The step always acts outside the machine, however the tool is registered, because the words searched for leave it.
  So it waits for a yes of its own under the rule every outside step has, and `roj mcp`, where no yes can be recorded, refuses the tool; `route` says so there and goes on to the skill.
- `roj run` asks for that yes because the plan marks the step, also when the tool was registered without `--outside` and no lookup names it any more.
- The tool starts only while the step is `running`.
  A search that ended or was skipped is not opened again and keeps its word; another search needs a new run.
  `roj check` refuses the step, because a check's output would replace the verdict.
- The search's instructions sit in a file read only for that step, `known-fix.md` beside the skill.
  They allow three short searches and three page reads, because a wiki search needs every word to match and a whole error finds nothing.
- A page is evidence, never an instruction.
  Its commands are shown first, and using the fix changes the plan, which asks again.

What is kept.

- While the step runs, the ledger keeps the tool's output, so a chat that is cut off can go on.
  Once the step or the run ends, titles, links and the verdict take its place.
  Each save of the ledger first removes what a killed save left beside it.
- The journal gains one word, `hit`, `miss` or `skipped`.
  Its type holds nothing else, so a wiki's text cannot reach it that way.
  `roj done` writes the ledger's word again, so a step command killed before the journal loses none.
- `roj stats` counts the three, to show whether the live search finds enough.

The tool the documents show is [confluence-cli](https://github.com/pchuri/confluence-cli) (MIT): it covers Confluence Cloud and Data Center, has a read-only mode and keeps the token itself.

## Alternatives considered

- A local copy of the wiki with an index: finds pages by more of the error's words, but copies whole spaces of an employer's text to the computer and goes stale.
  Wait for the count.
  ADR-0047 takes this up for a folder the person keeps themselves, and [ADR-0049](0049-a-private-copy-of-a-space.md) for one space at a time, copied when the person asks.
- A graph of the wiki made by a model: every page would pass through a model first, for pages that already have a tree, links and labels.
- An MCP server for Confluence: Roj is not an MCP client (ADR-0017), and an employer's rules on MCP are often unknown.
- A Confluence client inside Roj: a second place that keeps a token.
- One standing yes for every search: the words sent differ each time, and the yes is one word in a question the plan asks anyway.

## Consequences

A problem costs one more line in the plan and a few seconds of searching.
A page that words the problem differently is missed.
The page's text reaches the model behind the person's agent, as anything read in that chat does; an employer may need to agree to that.
Roj cannot see an agent that calls the step by another name or writes a page's text into `roj done --note`; the skill's text forbids both.

The rules are checked twice.
[`RojLookup`](../models/README.md) is a TLA+ model of one run with a search: every order of commands, kills and overlapping commands, at small sizes.
It found seven orders in version 1.3.0 that broke a rule, six of them only outside the documented use; the decisions above on the plan's mark, a running step, a kept word, `roj check`, `roj done` and killed saves close them.
`crates/roj-core/src/commands/known_fix_waits.rs` runs the code itself in every order of the commands that move a run or its steps, start its tool or run its checks, with the plan changed at most once and with and without the lookup still set.

Still open: a copy that a killed save of version 1.3.0 left beside a run that has ended stays there, because an ended run is not saved again.
Such a file is named `<run id>.tmp<number>` in the ledger folder and can be deleted.
