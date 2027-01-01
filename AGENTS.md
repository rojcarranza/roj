# roj - instructions for agents
Roj is a command-line companion that helps AI coding agents find, load and keep track of the skills they use.
It is written in Rust and calls no model itself.
## Layout
- `crates/roj`: the thin program: `main.rs`, `cli.rs`, and flags per command in `commands/<name>.rs`.
- `crates/roj-core`: every rule, one typed result per command, in `commands/<name>.rs`, with shared domain modules beside it in `src/`; it never prints.
  The files the program carries (the `/roj` skill, crew file, playbooks) are in its `embedded/`; `call-roj.md` there is a copy of the plugin's skill.
- `crates/roj-wiki`: the library that cuts, indexes and ranks a folder of Markdown pages, for other tools too; it uses no other crate here.
- `crates/roj/tests/cli/`: end-to-end tests (one binary) that run the real program in a scratch `ROJ_HOME`.
- `voice/`: the `roj-voice` listener, its own Cargo workspace that links no roj crate; check it with `cd voice` and the same fmt, clippy, nextest and deny commands (`.github/workflows/voice.yml`).
- `docs/`: PRD, architecture, tech spec, flows, build plan and decision records. `scripts/`: gate helpers.
- `proofs/`: the proofs of the rules in `docs/ARCHITECTURE.md` chapter 16; run them with `sh scripts/proofs.sh`.
## Run and test
- Needs Rust (pinned in `rust-toolchain.toml`), `cargo-nextest`, `cargo-deny`, `shellcheck`, installed Git and, on Linux, `jq`.
- Run: `cargo run -p roj -- list`.
- Tests: `cargo nextest run --workspace`; one layer at a time by the table below.
  Coverage counts only unit, integration and property tests. Reach new code from one of those.
- Setup: `mise run setup`
- Single file: `rustfmt --check --edition 2024 <file>`
- Quick check: `scripts/quick-check.sh`. Run it on your committed change before asking for a review: it starts with `sh scripts/plan-first.sh guard origin/main`, which judges commits only.
- TLA+ models of the design (needs Java; ten minutes): `scripts/check-models.sh`; see `docs/models/README.md`.
- Before a merge, run `scripts/mac-check.sh <head commit>` on the owner's Mac and post the status it prints; GitHub requires it, and runs its macOS job only on `main`.
  A change that touches only files listed in `scripts/linux-only-change.sh` needs no Mac or Windows run: the gate skips them and posts that status itself.
- The Mac check needs 4 processors and about 3 GB; keep other builds on a Mac to 4 processors in total, also when several run side by side.
- Not on a Mac: ask the first mate for that Mac run.
- Packages for crates.io, on a commit: `scripts/package-check.sh` (needs `jq` and the network).
- A version tag also publishes the crates to crates.io for good, so say that when asking to merge a release pull request; `scripts/publish-crates.sh` rehearses it.
- Release files and the install smoke test: `scripts/install-smoke.sh` (needs `dist` 0.34).
- When the text of `/roj` or its playbooks changes, run the job set by hand, `python3 job-set/run.py`, and compare it with its baseline; see `job-set/README.md`. It spends Claude allowance, so never add it to an automatic check.

## Working rules
- Find or create the issue first. Name the branch `<type>/<short-topic>`.
- Run `scripts/quick-check.sh`, then `git push origin <branch>`.
- Secrets live in Infisical. Never commit one or put one on a command line.
- Keep the README and documents current in the same pull request.
- Read VISION.md before judging what is worth building.
<!-- dod:standard start -->
## The dod standard

This block is dod's own text, and `dod block` prints it.
Work is done when the gate passes, and never because someone says so.

- Gate: `dod check`

What the gate asks:

- **Rule file.** This is the one rule file, and it has at most 8,192 bytes. It names the setup command, the gate and a check for a single file, as the lines `- Setup:`, `- Gate:` and `- Single file:`. It names no path that is gone, and no line number of a file.
- **Tests run.** The table under `## Test layers`, with the columns Layer, Command and Runs, names one command for each of static, unit, integration, property, end-to-end, model and fuzz. A program, a script or a package for a registry also needs smoke and contract. In each layer a test ran and passed.
- **Honest tests.** No test is focused or retried. A skip or an expected failure names its reason, an issue and an end date.
- **Fixes bring tests.** A change to code changes a test.
- **Coverage.** Tests run at least 95% of the changed lines, and no mark takes a line out of the count.
- **Format.** The formatter would change nothing.
- **Lint.** The change adds no finding, and no function is over 100 lines.
- **Types.** The code builds with no type error.
- **Files.** No change takes a code file over 1,000 lines or adds a built binary.
- **Secrets.** No change holds a secret.
- **Proven merge.** The branch holds all of main, and each check ran and passed.
- **Exceptions.** The line above a skip or a silenced check is a comment such as `dod: #123 until 2027-03-01`.
- **What was asked for.** A commit names its issue, as in `Closes #123`. Each acceptance line there ends with `Test: <name>`, and that test passed.
- **Release.** A new version has a changelog entry, release notes and a written way to roll back.

No program checks these, and they hold all the same:

- A failing test comes before the code.
- Evidence comes before a claim.
- The cause comes before a fix.
- A lesson becomes a lint step or a test before a written rule.
- Secrets live in a named store, never in the project.
- A project that needs crash reports has them.

Never lower a setting, delete or empty a test, change this block or skip the gate.
<!-- dod:standard end -->

## Test layers
What each layer holds is in `docs/tech-spec.md`, chapter 9.

| Layer | Command | Runs |
|---|---|---|
| static | `dod check --static` | gate |
| unit | `cargo nextest run --lib --bins` | gate |
| integration | `cargo nextest run --test 'int_*'` | gate |
| integration | `pytest job-set/tests` | gate |
| property | `cargo nextest run --workspace -E 'test(/^props::/)'` | gate |
| end-to-end | `cargo nextest run -p roj --test cli` | gate |
| model | `tlc proofs/tla` | gate |
| fuzz | `cargo nextest run --test 'fuzz_*'` | gate |
| smoke | `cargo nextest run -p roj --test cli -E 'test(/^smoke::/)'` | gate |
| contract | `cargo nextest run -p roj --test cli -E 'test(/^results::/) + test(/^agent_lines::/)'` | gate |
| contract | `cargo semver-checks` | gate |

## Maintaining this file
Keep it for what almost every session here needs.
Do not repeat the code or the personal rule file.
Prefer pruning to adding.

## Plan first

This project is planned before it is built, one stage at a time: `VISION.md`, `docs/PRD.md`, `docs/ARCHITECTURE.md`, `docs/BUILD-PLAN.md`.
A project whose `VISION.md` says `Size: small` has that one document.

- Run `sh scripts/plan-first.sh status` before you start. It names the open stage. Do that stage, then stop.
- A stage is approved when its document says `Status: approved <date>` on the main branch. The project owner approves it by merging the pull request that says so. Never merge it yourself, and never read a yes in a chat as the approval.
- Until the build plan is approved, write no product code, scaffold nothing, add no dependency or build file, and open no task or pull request for the build. Prototype and spike code stays in `docs/prototype/` and is thrown away.
- If asked to build before then, refuse, and name the document that is missing or not approved.
- A piece is done when its row in the build plan is marked `[x]`, its check passes, and `sh scripts/proofs.sh` accepts every rule it names. Never claim more than that output shows.
- A project whose `VISION.md` has a `Joined:` line had code before this plan. There a fix or a feature needs no piece, unless it touches code that `Covers` names for a rule no finished piece names. That change waits for the rule's proof.
- Only the owner drops or changes a rule to prove, by merging a pull request with documents alone.
- Never edit this section, `scripts/plan-first.sh`, `scripts/proofs.sh` or `.github/workflows/plan-first.yml` to get past a refusal.
