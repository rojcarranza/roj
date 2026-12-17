# Review skills compared: `ponytail-review` and `code-review-and-quality`

Run on 17 December 2026 to fix the starter pack's review pick (PRD PLN-8, ADR-0033).
Each skill was followed by its own independent agent that had not read the other, on three real changes to this repository:
a one-line fix (`b2c58e0`), a medium feature (`81318df`) and a large feature, core source only (`613bf93`).
Neither agent ran tests or reproduced a finding; counts are the agents' own, from reading.
One model, one run per cell: this shows how the skills behave, not how often.

| | `ponytail-review` (889 words) | `code-review-and-quality` (3,462 words) |
|---|---|---|
| Fix, 1 line | 0 findings, ship; about 190 words | 2 optional or FYI, approve; about 370 words |
| Feature, 628 lines | 3 findings (1 defect, 1 test gap, 1 opinion); about 720 words | 8 findings (3 plausible defects, 5 opinions); about 900 words |
| Feature, core source | 6 findings, all with a concrete case (4 defects); about 1,050 words | 12 findings (about 5 defects, 7 opinions); about 1,500 words |
| Findings with a concrete failing case | 8 of 9 | about 9 of 22 |

Both found the blocking call inside the MCP server and the briefly readable config file.
Only the first found that `setup` drops settings a person added to the `roj` entry and the lost step proof when two writers share a ledger.
Only the second raised that an approved step that acts outside the machine can run again with no new yes; that point was not reproduced and is the one to check first.

## Result

The pick stays `ponytail-review`: about a quarter of the skill text, half the findings with no opinions padded in, and a concrete case for nearly every finding, which is what a short list for an agent needs.
Its cost is that it drops suspicions it cannot show from the repository, so it can miss a real one such as the re-run above.
`code-review-and-quality` stays the runner-up; add it with `roj add addy` and prefer it with `roj add --prefer review=addy/code-review-and-quality` for a change where breadth matters more than a short list.
The raw reviews are not committed; they hold findings on code that has since changed.
