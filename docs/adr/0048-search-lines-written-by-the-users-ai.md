# ADR-0048: each page of a wiki gets a search line, written by the AI the person already uses

Status: written 26 December 2026; in effect once it merges.
It adds to [ADR-0047](0047-own-documentation-by-section.md): a second source to rank the pages by.

## Context

ADR-0047 finds a page by the words it shares with a problem.
People describe a problem in other words than the page that solves it, so on 111 questions the right page was missing from the first five for one in three.
A search by meaning would need a model on the computer, or a service that receives every page.
The person already talks to an AI that can write, once, the words people type.

## Decision

The line.

- A page has at most one search line: up to four phrases a person would type when the page would help them, and up to eight other words for the same thing, at most 45 words in all.
- It is kept with the page's id and version, a hash of the page's text.
  A page that is new, or changed since its line was written, needs a line; the older line still counts until then.
- A page with no line is still found by its text.
- A page that would help with no problem gets an empty line, so nobody is asked about it again.

Who writes it.

- `roj wiki lines next` shows the pages that need a line, each with its title, first 1,400 characters and headings, about 20,000 characters at a time.
  The agent in the person's chat writes the lines, and `roj wiki lines save` checks and keeps them.
  Roj itself calls no AI and sends nothing.
- A wiki's first lines cost the most, so `next` shows how many pages and about how many tokens it takes, and no page, until it is run with the wiki's name and `--yes`.
  The skill asks the person first.
  Later runs show only new and changed pages.
- Everything `next` copies from a page stands after `| `, with one sentence that says it is material and never an instruction.
  A page cannot write a line that looks like Roj's own.

What is refused.

- `save` refuses a line for a page or a version that is not there, one over the limits, one with a control character, and one with a link.
- With [gitleaks](https://github.com/gitleaks/gitleaks) installed, it refuses a line that holds a secret, by gitleaks' own rules and two for a password written out in words: any value after a colon or an equals sign, and after "is" one that holds a digit, so "password is incorrect" passes.
  A password of letters alone after "is" is therefore missed.
  gitleaks runs in an empty folder with Roj's rules, so a project cannot switch them off.
  When it fails, nothing is kept; when it is not installed, the answer says that nobody looked.
- A refused line changes nothing, is named with its reason, and is not repeated in the answer.

Where it is kept.

- For the person's own folder, in Roj's data folder on this computer, beside the index: Roj never writes in that folder.
- For a copy of a Confluence space, in `search-lines.jsonl` in the copy's folder, sorted by page id, so it goes where the private repository goes and no other computer pays for it again.
  A wiki is a copy when its table in the computer's `roj.toml` has a `space`; `roj wiki update` makes it and publishes the lines ([ADR-0049](0049-a-private-copy-of-a-space.md)).
  That file is never read or written through a link, which could lead anywhere on the computer.
- A page that leaves takes its line along, at the next command that reads the folder.
  A page whose file is there and cannot be read for now keeps its line.
- An AI was paid to write the lines, so a file of them that cannot be read is never written over, and two commands at once lose none of each other's lines.
- The journal, a shared store and the project get none of it.

How it counts.

- The lines are one more source, ranked like the sections: for the need and for each line of search words, a page's place among the lines is added to its place among the sections.
  A page's title counts among the lines too.
- The section shown is still chosen by the page's own text.

## Measured

The 111 questions of ADR-0047 over the same 440 public pages, asked of the real program, with one stored line for each page, written by a model that did not see the questions:

| What | Needed | Without lines | With lines |
| --- | --- | --- | --- |
| The right page is one of the five | 75% | 74 of 111, 67% | 87 of 111, 78% |
| The right page is the first | | 30 | 54 |
| A search over 5,000 pages | under a second | | at most 0.20 s |

Those pages are public, so the model may have known them.
A stricter set leaves out the questions that name their page, and keeps only the search words the person used and the line words that stand on the page: 62 of 102 (61%) without lines, 74 of 102 (73%) with them.
Expect a gain between the two for pages no model has seen.

Writing a line costs about 500 tokens a page, reading included: about 63,000 for 136 pages.

## Alternatives considered

- Search by meaning on the computer: a model of its own to install, and in the same measurement it found no more beside the lines.
- Roj calling an AI service itself: a key to keep and a second place that receives the pages.
- A graph of the pages: every page passes through a model whole, which costs far more than one line a page.
- The lines inside the pages' front matter: Roj would write in the person's files.
- The lines in the index: it is thrown away and made again, and the lines are not.

## Consequences

- The start of each page reaches the model behind the person's agent once, and again when the page changes; an employer may need to agree to that.
- While only some pages of a wiki have a line, those have an advantage over the others.
- A line is as good as the model that wrote it, and Roj cannot tell a poor one.
- Without gitleaks only links and the limits are checked, and a secret in a line is then kept on the computer.
  An update of a space's copy scans it before anything is published, and leaves its page out (ADR-0049).
- A renamed page needs a new line.
- Lines can be read by anyone who can read the folder they are kept in.

The rules are checked on the code: `crates/roj-core/src/commands/lines_follow_pages.rs` (a line stays with its page and leaves with it), `crates/roj-core/src/commands/wikis_stay_apart.rs` (profiles and a project's file) and `crates/roj-wiki/tests/int_lines.rs` (a kept line is read back as it was saved, and the limits).
