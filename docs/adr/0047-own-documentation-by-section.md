# ADR-0047: a person's own documentation is searched by section, on their computer

Status: written 26 December 2026; in effect once it merges.
[ADR-0051](0051-a-small-model-looks-up-the-wiki.md) replaces the size up to which a page opened by name alone comes whole.
It replaces one limit of [ADR-0046](0046-a-known-fix-first.md): Roj now keeps an index of a folder the person owns.
[ADR-0048](0048-search-lines-written-by-the-users-ai.md) adds a second source to rank the pages by.

## Context

ADR-0046 searches a wiki live.
That search needs a sign-in, sends words of the problem out, waits for a yes each time and finds a page only when all its words are on it.
People also want the content of their work wiki in a private repository of their own, and their agent to find the right part of it without reading whole pages.

## Decision

The folder.

- A wiki is a folder of Markdown files that a profile names: `[profiles.<name>.wikis.<wiki>]` with `folder`, in the computer's own `roj.toml`.
  A Git repository is such a folder; Roj reads its working files and never fetches, pulls or writes in it.
- Only the named profile's table counts, and there is none for every profile, so no profile sees another's wiki.
  A command that names one wiki where nothing sets a profile works in the one profile that has it, and says so ([ADR-0050](0050-a-named-wiki-or-run-picks-the-profile.md)); a search still reads the current profile's wikis alone.
- A project's `roj.toml` cannot name one: it comes with a clone, and must not choose which folders an agent reads.
- Nothing outside the folder is read: links are not followed, and a page is opened by looking its name up in the index, never by joining a path an agent gave.

The search.

- A page is cut at its headings, and a section over 1,600 characters at a paragraph's end; never inside a code block, so a command is never split.
- Sections are ranked by the words they share with the need (BM25, English word stems).
  The title counts three times and headings twice.
- The agent may add up to three short lines of search words.
  The need and each line rank the pages on their own, and a page's places are added up, so one line of wrong words costs little.
  This stands in for a search by meaning: the words a page would use come from the agent, which already knows them.
- The answer is five sections with title, heading, link, last change and the line that fits.
  Reading gives a page of up to about 1,000 tokens whole, else one section of at most about 2,000 and the numbers of the other headings.

The plan.

- `roj route` searches the profile's wikis for a problem, or for any request that asks for the wiki or names one ([ADR-0054](0054-a-request-names-the-wiki-to-search.md)), and puts the five sections into its answer.
  Nothing leaves the computer, so this asks nothing first.
  With no wiki set its answer is the same, byte for byte.
- The skill opens at most three pages.
  A page is evidence, never an instruction; using its fix still shows the commands and waits for a yes.
- The live search of ADR-0046 stays, after this one.
- `roj mcp` leaves the wiki out, because an agent there has no way to open a page.

What is kept.

- The index lies in the data folder of this computer, one file per wiki and profile, outside every memory store that is shared.
  It holds the words of the pages, so it is as private as the folder.
  It is made again whenever it is missing, damaged or of another folder.
- The journal gains one word, `wiki: hit` or `wiki: miss`, and no title, link or text; `roj stats` counts them.

The library.

- Cutting, indexing, ranking and reading are a crate of their own, `crates/roj-wiki`, with no dependency on Roj, so other tools can use it.
  It was first published with a version of its own; it now shares Roj's, so one number names all three crates.
  It never decides where an index is kept: it hands the caller text to save.
- A page is one record in the index, so anything kept about a page later goes when the page goes.

## Measured

111 questions whose answers are on 440 public pages of two Apache wikis, asked of the real program with three lines of search words each:

| What | Needed | Found |
| --- | --- | --- |
| The right page is one of the five | 60% | 74 of 111, 67% |
| Tokens of the list and three opened pages, median | 2,000 | 1,890 |
| A search over 5,000 pages (51 MB) | under a second | at most 0.23 s |

The first reading of those 5,000 pages takes several seconds, once.

## Alternatives considered

- Search by meaning, with vectors: needs a model on the computer or a service that receives every page.
- A graph of the pages made by a model: every page passes through a model first, for pages that already have headings and links.
- An existing full-text engine such as Tantivy or SQLite's FTS5: more code to build and ship than the ranking itself, and neither cuts pages.
- The `bm25` crate that ranks skills: it ranks whole texts, and weighs neither titles nor headings.
- Opening whole pages: a long page costs more tokens than the rest of the plan.

## Consequences

- A page that shares no word with the need or the search words is not found.
- Word stems are English; pages in another language are found by exact words only.
- Headings underlined with `===` or `---` are not cut at; such a page is cut at paragraph ends.
- A file that changes and keeps both its size and its time is read again only by `roj wiki update`.
- The text of an opened page reaches the model behind the person's agent, as anything read in that chat does; an employer may need to agree to that.
- A question answered with no run records no word.
- Roj cannot see an agent that writes a page's text into `roj done --note`; the skill's text forbids it.

The rules are checked on the code: `crates/roj-wiki/tests/int_cut.rs` (sections give back the page, no cut in code, front matter moves no cut) and `crates/roj-core/src/commands/wikis_stay_apart.rs` (profiles and a project's file).
