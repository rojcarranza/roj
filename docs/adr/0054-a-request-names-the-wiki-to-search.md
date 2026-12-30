# ADR-0054: a request names the wiki to search

Status: written 30 December 2026; in effect once it merges.
It widens which words ask for the wiki in [ADR-0046](0046-a-known-fix-first.md) and [ADR-0047](0047-own-documentation-by-section.md), and gives `roj wiki search` a limit that [ADR-0050](0050-a-named-wiki-or-run-picks-the-profile.md) can use.

## Context

A person with two wikis asked "check in pst wiki how to request a cluster" ([#221](https://github.com/rojcarranza/roj/issues/221)).
`roj route` searched nothing and said nothing, because it knew only the words "check the wiki".
A search by hand looked in every wiki, so the pages of another one could come first.

## Decision

- **A request that names a wiki of the profile searches that wiki**, whatever its kind.
  It is named by its name or by the key of the space it copies: "pst wiki", "wiki apa", "the pst and apa wikis", "look in pst", "what does pst say".
  Without the word "wiki" a name counts only where the request looks in it, because a wiki may be called `notes`.
- **Other wordings ask for the wiki too**: "look in our wiki", "what does the wiki say", "search the wiki".
  Words that turn it away ("don't look in the wiki") or change it ("update the wiki", "add a page to the pst wiki") do not.
- **Other wikis come apart.**
  Only when the named one has no page for it does the answer go on with the pages of the others, under `other wikis:`.
  A page that shares one word is still a page found, and only a reader can tell that it does not fit; so the skill and the helper then search once more in all of them.
- **A named wiki that cannot be searched says so**, with its `offer:` or `problem:` line, and `roj wiki search` ends with that error.
- **With a lookup set, the live search looks in the spaces of the wikis named.**
  A wiki that is a folder has no live search, so its name alone adds none.
- **The words that name the wiki are left out of the search**: "pst wiki" says where to look, not what for.
- **`roj wiki search --wiki <name>` searches that wiki and shows no other**, also where nothing sets a profile.
  It takes the names a request can use: `pst` finds a wiki called `pst-wiki`, and the copy of the space `PST`.
- In a request `roj` finds the name, not the agent.
  The helper on a small model is told to add `--wiki`: asked to pass the question on as it is, it left "in the hive wiki" out in five of seven tries, and so searched every wiki.

## Alternatives considered

- Leaving the name to the agent in `roj route` too: a wiki may be called by an ordinary word, and only `roj` knows which names there are.
- Showing all wikis' pages with the named one's first: the first page that seems to fit may then be of the wrong wiki.
- Any mention of a wiki's name: "fix the typo in notes" would search a wiki called `notes`.

## Consequences

- The words are English, as those of ADR-0046 are.
- A wording that is not known still searches nothing, unless the request is a problem.
- A request that only talks about a named wiki, such as "the pst wiki parser fails", searches it too; that costs a search on this computer.

## Traces to

PRD RTE-5, RTE-6 and RTE-9.
