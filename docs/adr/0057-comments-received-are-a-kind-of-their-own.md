# ADR-0057: comments received in a review are a kind of their own

Status: written 31 December 2026; in effect once it merges.
It adds a job to [ADR-0033](0033-starter-pack.md) and, for a call that names no kind, one rule by words to [ADR-0013](0013-routing-bm25.md).

## Context

"I got review comments on my pull request, help me address them" was answered with the review playbook and the skill for giving a review ([#299](https://github.com/rojcarranza/roj/issues/299)).
The starter pack has a skill for receiving one, `superpowers/receiving-code-review`, but no playbook and no job named it.
A single comment worded as a bug, such as "the reviewer says this crashes on an empty list", got the bug playbook.

Measured on the program before this change, with only the starter pack:

- Of 27 handwritten requests to deal with comments, none loaded the skill for it, whether the agent named no kind, `review` or `bug`.
- The same request to three other sets of 60, written by three AI models: none.

## Decision

- **A kind and a playbook, `feedback`**: `receive-review`, `tdd`, `simplify`, `verify`.
  The job `receive-review` is `superpowers/receiving-code-review` in the starter pack, and `[prefer]` changes it as it does any job.
- **The agent names the kind**, and the text of `/roj` says how the two differ: `feedback` when someone or a bot already reviewed the person's change, `review` when the agent is to review.
  The kind an agent names always decides, whatever the words say.
- **With no kind named, a few patterns read the words**, and in doubt they say no.
  Words that ask for a review win over words about comments: "review my PR again, I addressed the comments" is a review.
- **The `feedback` playbook is never chosen by its `when` text**, because those words stand as often in a request to give a review.
- **A few comments run direct**, as a small bug or feature does ([ADR-0053](0053-the-path-fits-the-size-of-the-job.md)).
  One command loads the receiving skill first, because it judges whether a comment is right, and then the two skills of every code change (PLN-9).
- **A skill that gives reviews never stands in for the missing one.**
  Where the pack's skill is not registered, another can do the job only when its text speaks of receiving, responding or addressing.
  The words "review", "feedback" and "comments" do not count, because a skill that gives a review says them too.

## What the measurements say

354 wordings in all: 147 deal with comments received, 119 ask for a review and 88 are other work that speaks of comments or reviews.

| How the kind is found | Comments received | Asks for a review | Other work |
|---|---|---|---|
| Three AI models, each given the sentence in `/roj` | 141, 145 and 147 of 147 | 119 of 119, all three | 88 of 88, all three |
| The patterns, on 60 requests kept aside until they were final | 18 of 60 | none taken for comments received | none taken |

So the patterns only help a call without a kind, and the agent's own reading is what makes the route right.
They would find more if they were looser, and would then take requests to give a review.

## Alternatives considered

- Only a playbook, found by its `when` text like the others: the best of the texts tried found 16 of the 27 handwritten requests, and requests to give a review that still got theirs fell from 18 to 8 of 19.
- The skill as a step of the `review` playbook: a request to give a review would then load it too.
- Only the patterns, with no kind for the agent to name: they miss most free wordings.
