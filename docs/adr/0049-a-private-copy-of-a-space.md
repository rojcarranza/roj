# ADR-0049: one Confluence space is copied into a private repository, when the person asks

Status: written 26 December 2026; in effect once it merges.
It replaces one limit of [ADR-0046](0046-a-known-fix-first.md): Roj now copies a wiki, one space at a time.

## Context

ADR-0047 searches Markdown files a person keeps.
A team's knowledge is in Confluence, and the person wants its content in a private repository of their own, apart from everything else, for their agent to search.
Such a copy moves an employer's text, so what it leaves out matters more than what it holds.

## Decision

The setting.

- A wiki of a profile names either a `folder` or a `space`, with the registered `tool` that reads it and the `repo` the copy goes to, in the computer's own `roj.toml` only.
- `roj wiki update` copies the space when a person runs it or says yes to an offer; nothing copies by itself.

Reading the wiki.

- Every request goes through `confluence-cli`'s `api` command as a GET, with the tool's read-only mode set.
  Roj sees no token.
- Data Center answers `content` with version, pages above, labels and read restrictions at once.
  Atlassian's published interface for Cloud no longer has that request, so Roj asks its second interface for the pages and folders, and `content/search` or `restriction-state` for the restrictions.
- The list is followed by the next address the wiki gives, never by counting.
  A page of the last copy that the list leaves out is asked for by itself: when it is still there, the list was not whole and the update ends.
- Only the text of new and changed pages is read.
- A request that gets no answer within two minutes is stopped and sent once more, which is safe because it only reads.
  When the second gets none either, the update ends and changes nothing.
  `confluence-cli` waits without a limit, so Roj has to set one.
  Two copies of a public space of 1,714 pages ended on such a request; 1,059 later ones to that wiki were all answered, so what held those two up is not known.
  It may have been a lost connection, or a wiki that said "too many requests": `confluence-cli` then waits without a word, for as long as the wiki asks but at most a minute, and does so three times.
- A page whose text the wiki cannot give is left out and named by its number, and the update goes on.
  When the last copy has the page, the new one keeps it as it was, with its old version, so each update asks for its new text again.
  Data Center leaves such a page out of a list and a search that ask for texts, without a word, and answers 500 when it is asked for by itself.
  Of four public spaces two had such pages, 7 and 9 of them, and could not be copied at all.
  A 500 counts as being about one page only when three things hold: the request was for that page's text by itself, the wiki still shows the page without its text, and it gives the text of one of up to five other pages when asked right after.
  The second answer also says who may read the page now, so a page that was restricted meanwhile is not kept.
  Any other 500 ends the update, which then changes nothing.

What is left out.

- A page is copied only when the wiki said that nobody is named in its read restriction, and said so of everything above it.
  "The wiki did not say" counts as restricted.
- A page the wiki refuses to show this person counts as restricted too.
  Data Center answers 403 for such a page, with `authorized` false and `valid` true (the request had no errors), and its list leaves the page out but still names it above the pages below it.
  The update goes on without everything below it, and a page of the last copy that is refused this way leaves the copy.
  Any other 401 or 403, and every one for the space itself or a list, is a refused sign-in and ends the update.
  A caller whose sign-in has ended gets that same 403, or a 404 or an empty list.
  So the update asks for the space once more after it has read every page, and ends without a change when the wiki no longer shows it.
- Pictures, attachments, comments, older versions, author names, mentions and personal spaces.
  E-mail addresses are masked, but `git@` is kept, because it starts a repository's address.
- A page in which `gitleaks` finds something, in its text, title or search line, with its own rules and the two that search lines are checked with (ADR-0048).
  In a page's text and title a third rule takes any word of six characters or more after "password is" for a password, so a harmless page is left out rather than a password copied.
  Search lines are spared that third rule, because people type "password is incorrect" when they search.
  A line saved while gitleaks was not installed is scanned here for the first time, and a secret in it leaves its page out.
  Before each scan of a copy the scanner has to find a planted password, so one that cannot see never lets a page through.

The copy.

- One folder: `roj-wiki.toml` (the marker), `pages.jsonl`, `search-lines.jsonl` and a Markdown file for each page.
  Code and noformat blocks are kept letter for letter.
- The repository's `main` has one commit with none before it, pushed with a lease on the commit that was read, so a commit someone else made meanwhile is never lost.
- Roj writes only when the repository has no branch or tag, or holds the marker of the same space on the same wiki.
  It first asks the repository's https address without any sign-in; an answer means anyone can read it, and Roj refuses.
  Without a clear "sign in first" it refuses too: "not found" may only mean that Roj guessed the web address of an SSH one wrongly.
- On the computer the new folder is put beside the old one, and one small file that says which counts is replaced in one step.
- Another computer starts from the repository's copy.
- Search lines saved on a computer go into its copy at once and into the repository with its next update.
  An update takes over the lines of the copy it replaces, read under the lock that saving takes, so one saved while the wiki is read is not lost.
  When two copies each have a line for a page, the one written for the page as it is now counts.

Using it.

- The search is ADR-0047's, and each result also names the page's number, version and day of the copy.
- When a page fits and a lookup is set, the plan's known-fix step opens that one page live, under the yes it already needs, and compares versions.
- After 7 days Roj offers an update; after 45 it leaves the copy out, and the plan is the one made with no wiki.

## Measured

On Apache's public Data Center wiki, with no sign-in:

| Space | Pages in the wiki | Left out for a possible secret | Code and noformat blocks in the copied pages | Missing from the copy | Time of the first copy |
| --- | --- | --- | --- | --- | --- |
| Maven | 136 | 1 | 133 | 0 | 10 s |
| Hive | 304 | 6 | 1,194 | 0 | 19 s and 42 s in two runs |

The third rule accounts for the page of Maven and 3 of Hive's 6; they say things like "token is required".

## Alternatives considered

- Pushing each update as a new commit: keeps every deleted and restricted page in the history.
- A clone that is pulled and committed to: the same history on each computer, and a second copy of everything.
- A pause between requests, against a request that gets no answer: those 1,059 requests had none, up to five of them at a time, and the wiki never answered "too many requests". Three seconds each would add five minutes to a space of 1,700 pages.
- Asking again for a text the wiki answered 500 for: the pages that were seen gave the same answer every time, and the next update asks again anyway.
- Asking for changed pages by date: misses deletions and restrictions, which change no page's date.
- Copying what is restricted for this person too: the repository's readers are other people than the page's.
- `git-filter-repo` or a finished exporter: neither knows which page the wiki restricts.
- An access token for Roj itself: a secret to keep, for a sign-in the tool and Git already have.

## Consequences

- A name that someone typed into a page stays in the copy, and so does a secret `gitleaks` does not know.
- Anything shaped like an e-mail address is masked, also `user@host.example.com` in a command.
- Example passwords in documentation leave a page out.
- A page that says "password is incorrect" or "token is required" is left out too, and the user sees its title.
- In a search line, a password of letters alone after "is" is missed (ADR-0048).
- A server can keep replaced commits until it cleans up; only the person can delete the repository.
- A page that is kept without its new text is older than the day of the copy says; the version and the day of change that a search shows with it are its own.
- The first copy of a list that is cut short and says it is whole cannot be told from a small space.
- The repository's address answers "sign in first" for a missing repository as well; the push then fails and nothing is copied.
- The requests for Cloud follow Atlassian's published interface and were checked against answers in its shape, not on a real site.

What is left out is rule R13 of [ARCHITECTURE.md, chapter 16](../ARCHITECTURE.md#16-rules-to-prove), proved in Lean in `proofs/Rules/R13.lean` and compared with the program on the cases in `proofs/cases/R13.txt`.
The rules are also checked on the code: `crates/roj-core/src/wiki_copy/rules.rs` (restrictions, requests that go wrong, pages without a text, whose repository, search lines), `crates/roj-core/src/commands/wikis_stay_apart.rs` (profiles) and `crates/roj/tests/cli/wiki_copy.rs` with `wiki_copy/repository.rs`, `wiki_copy/restricted.rs` and `wiki_copy/textless.rs`.
