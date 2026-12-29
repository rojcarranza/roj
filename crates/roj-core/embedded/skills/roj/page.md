# Review the plan on a page

If the user answers `page`: `roj ledger page <id>`.
If it names a `review_tool`, run the `next:` line with your terminal (ask first if it says the tool acts outside this machine) and read the notes the tool returns.
Change the plan, saving it with `roj ledger revise <id>` (same JSON on standard input), redraw the page and ask again.
Without a review tool the plan stays in this chat and you do not offer `page`; only "go" starts the run.
