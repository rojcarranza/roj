# Roj architecture

Status: approved 2026-12-27

Written 11 December 2026 for the go signal.

This document says what the parts of Roj are, how they fit, and where each decision lives.
It is the "how the parts fit" document.
For requirements see [PRD.md](PRD.md); for step-by-step flows see [flows.md](flows.md); for files, commands and the Rust design see [tech-spec.md](tech-spec.md).
Each decision has a record in [adr/](adr/README.md), cited as ADR-NNNN.

## Contents

1. [Overview](#1-overview)
2. [The pattern](#2-the-pattern)
3. [The skill and the engine](#3-the-skill-and-the-engine)
4. [Registry: registering, updating, removing, conflicts](#4-registry-registering-updating-removing-conflicts)
5. [Routing, playbooks and run modes](#5-routing-playbooks-and-run-modes)
6. [Plan, ledger and checks](#6-plan-ledger-and-checks)
7. [Tools and tool collections](#7-tools-and-tool-collections)
8. [Memory, profiles and preferences](#8-memory-profiles-and-preferences)
9. [Advice and the user's own notes](#9-advice-and-the-users-own-notes)
10. [Hosts and the optional start line](#10-hosts-and-the-optional-start-line)
11. [The Infinitary bridge](#11-the-infinitary-bridge)
12. [Voice](#12-voice)
13. [The built-in set](#13-the-built-in-set)
14. [The field](#14-the-field)
15. [Scope limits](#15-scope-limits)
16. [Rules to prove](#16-rules-to-prove)

## 1. Overview

Roj is two things that ship together.

- **The skill, `/roj`.**
  One short Markdown skill that every host on the computer lists.
  It restates a need, classifies it, asks the engine for a shortlist, writes a plan, waits for a yes when one is needed, hands large steps to the host's subagents, runs the project's checks and reports with evidence.
  All judgment is the host agent's.
- **The engine, `roj`.**
  One Rust program with no runtime to install.
  It keeps everything that must be exact and repeatable: which skills and tools exist, at which commit, what changed upstream, which fit a need by text and history, what was used where, and whether a tool may run.
  It never calls a model and never needs the network to route; `/roj` asks it to refresh the sources the computer follows first, and goes on without them when they cannot be reached (ADR-0045).

![Diagram: the user talks to the roj skill in the host agent, which calls the roj engine and its registry, router, journal, tool runner and MCP mode.](diagrams/architecture-overview.svg)

**Layers.**
Four, and only one is new to the hosts: (1) the host's list of one skill; (2) the skill's text and the agent's judgment; (3) the engine's commands; (4) files on disk the user owns.
See ADR-0002.

**Why this shape.**
Hosts load every listed skill into every chat, so listing one keeps the always-on cost to one name and one description.
Everything smart about choosing stays in that skill's text and in the agent; everything exact stays in a program that tests can pin down.
See ADR-0002 and ADR-0003.

## 2. The pattern

Infinitary gives a person one lead agent that hands work to crewmates.
Roj gives one chat the same shape one level down: you state the need, `/roj` chooses the skills and hands steps to subagents.

| Infinitary | Roj |
|---|---|
| You talk to the first mate | You talk to `/roj` |
| The first mate hands work to crewmates | `/roj` hands steps to the host's subagents |
| Tasks live in sessions and worktrees | Runs live in ledgers beside the project |
| Cards ask for a decision | The plan step asks for a yes |

The crew lives inside the chat because that is the only crew an editor agent at work allows.
Work that needs separate sessions, worktrees and pull requests stays Infinitary's job; chapter 11 shows how a chat hands such work over.

## 3. The skill and the engine

### What the skill does

1. Restates the need in one line and classifies it (idea, feature, bug, refactor, review, feedback, research, docs, or other; `act` is also accepted for a need that drives a tool).
2. Asks the engine once: `roj route --refresh`.
3. Writes a plan, and waits for a yes when chapter 6 says so.
4. Loads each chosen skill with `roj load` and runs the steps: direct, as a playbook or with a crew.
5. Runs the project's checks with `roj check` and records proof.
6. Reports, and records the outcome with `roj done`.

It passes the user's words to each subagent unchanged.
Its text stays under 150 lines and 9,000 bytes; what few runs need sits in files beside it, read only when their line applies ([ADR-0053](adr/0053-the-path-fits-the-size-of-the-job.md)).

### What the engine does

Registers, pins, stores and merges.
Ranks candidates by plain text match over each skill's name, description and job, then lifts skills used in this project, weighing the outcome of those runs, and skills marked as preferred.
Writes the journal and the ledgers.
Runs a registered tool after three checks.
Serves the same typed results as text, JSON or compact agent output, and over MCP.

### The three calls of a normal request

A request costs three short engine calls: `roj route` (shortlist), `roj load` (print the chosen skills' text and write the journal line), `roj done` (record the outcome).
Runs with a plan add `roj ledger` calls and `roj check`.
`roj load` prints the text itself, because an agent that opens the file in a request of its own sends the whole chat again; see [ADR-0052](adr/0052-load-prints-the-skills-text.md).

### One type per command

Each command returns one typed result in a library, and the program only prints it.
The command line, the MCP mode and the skill's agent output all give the same answer because they print the same value.
See ADR-0005.
A person at a terminal gets a separate text view built from the same value; see ADR-0041.

### Code map

Where each kind of thing lives.
Each command has a file of the same name in both crates.

| Kind of thing | Where |
|---|---|
| Program start, output format choice, printing, exit code | `crates/roj/src/main.rs` |
| Flags every command accepts | `crates/roj/src/cli.rs` |
| The command list and the dispatch to the core | `crates/roj/src/commands.rs` |
| One command's flags and their conversion into the core's arguments | `crates/roj/src/commands/<name>.rs` |
| One command's rule: its arguments type, its function, its typed result and the `Report` impl that gives its text lines; `update` and `ledger` keep theirs in `commands/<name>/result.rs` | `crates/roj-core/src/commands/<name>.rs` |
| Rules shared by commands: manifest, lock, store, skill, state, registry, paths, fetch, merge, atomic file writes | `crates/roj-core/src/<name>.rs` |
| What the library offers the program | `crates/roj-core/src/lib.rs`, the only place with `pub use`; every module is crate-private, and `Ctx` hands the program nothing but `Ctx::new` |
| Cutting, indexing, ranking and reading a folder of Markdown pages; a library of its own that knows nothing of Roj | `crates/roj-wiki`; `crates/roj-core/src/wiki.rs` says which folders and keeps the index |
| Copying a Confluence space: its requests, which pages may be copied, its text as Markdown, the search for secrets and the repository | `crates/roj-core/src/wiki_copy.rs`, with one file for each beside it |
| The proofs of the rules in chapter 16, run on each pull request | `proofs/`, `scripts/proofs.sh` |
| End-to-end tests of the real program | `crates/roj/tests/cli/`, one test binary: `main.rs` lists the files, `support.rs` holds the shared fixtures |
| Integration tests: the wiki library with real folders and pages, `roj-core` with real collections in Git and with the program that reads Jira tickets, and what the project itself runs, such as its plan check | `int_*.rs` in the `tests/` folder of `crates/roj-wiki` and `crates/roj`, one test binary each |
| Property tests, which hold a promise for generated input | the modules `props`: `crates/roj-core/src/props.rs`, and `crates/roj/tests/cli/props.rs` for the program |
| Fuzz tests, which hand a reader what random bytes make | `crates/roj-wiki/tests/fuzz_page.rs` |

`roj-core` never prints: only `crates/roj` writes to the terminal, and the lints `print_stdout` and `print_stderr` enforce it.
A new command adds:

1. `commands/<name>.rs` in `roj-core`, with a `mod` line in its `commands.rs` and a `pub use` line in `lib.rs`.
2. `commands/<name>.rs` in `roj`, with a `mod` line, a `Cmd` variant and a dispatch arm in its `commands.rs`.
3. A test file in `crates/roj/tests/cli/`, with a `mod` line in its `main.rs`.

Each file starts with its public items, then the helpers they use, then any tests.

## 4. Registry: registering, updating, removing, conflicts

### Registering

`roj add` writes three things on the machine and copies nothing into a host's folders:

1. The **manifest**, `roj.toml`: what the user asked for, with its source.
2. The **lock**, `roj.lock`: the exact commit and content hash of each skill.
3. The **store**: the skill's files, plus an untouched copy of each as installed.

After this the skill can be found by `roj route` and is read from the store when chosen.
Only the `roj` skill lives in a host's folder.

| You want | You type | What changes |
|---|---|---|
| A known collection by short name | `roj add superpowers` | Every skill in that repository, pinned at today's commit |
| Any repository on GitHub | `roj add owner/repo` | Every skill found in it; a full Git address works too |
| One skill from a collection | `roj add addy/code-review-and-quality` | That skill, under its source name |
| A private repository or a local folder | `roj add owner/team-skills` | The same, using the machine's own Git sign-in |
| A skill once | `roj try matt/grill-me` | Nothing recorded |
| In words from a chat | "add the superpowers skills" | The skill runs the same command and shows the trust summary first |

Names carry their source: `superpowers/test-driven-development`.
Two collections that ship the same skill name register side by side.
See ADR-0006.

Two scopes: **machine** (every project, in the machine's config) and **project** (the project's committed `roj.toml`). `roj list` shows both.
Inside a project, the project's pin wins.

A repository that is registered keeps the name it has when it is added again, by short name, as `owner/repo` or by its https or ssh GitHub address.
An http or git address is read as another repository, because one that is not encrypted must not become the address of a registered source.

A **trust summary** is printed on add and on update: licence, scripts, tools asked for, size.
A skill's licence is the one in the licence file nearest its folder, so a skill that ships its own licence file is shown under it rather than under the repository root's.
Nothing third-party is copied into Roj's repository; skills come from their source at a pinned commit and keep their licence.

### Updating

`roj outdated` says what changed upstream. `roj update` takes the untouched copy as the base, the user's edited copy as one side and the new upstream copy as the other, and runs a three-way merge with the installed `git merge-file`.
A clean result is written.
A conflict writes nothing and tells the user which file. `roj update --undo` restores the last state.
See ADR-0007 and ADR-0035.

### Skill state

Every skill is in exactly one state, computed by one function from four facts: the manifest line, the lock line, the stored base copy and the working copy.
The eight states are `current`, `edited`, `behind`, `edited-behind`, `drifted`, `conflicted`, `missing` and `unmanaged`.
Every command reads one table of state by command; a table test fails when a state has no way out.
See ADR-0008 and [tech-spec.md, chapter 3](tech-spec.md#3-skill-state-one-function-one-table).

### Removing

| You type | What happens |
|---|---|
| `roj remove addy/code-review-and-quality` | Its manifest line, lock line and stored copy are removed. Journal lines stay. |
| `roj remove superpowers` | Every skill from that source is removed. |
| `roj remove --unused` | Roj lists them first and asks. |
| `roj remove --undo` | The skills return at the same commit, with the user's edits. |

Before removing, Roj checks three things.
**Something depends on it:** if a playbook or a preference names the skill, Roj says where and stops; `--force` removes it, and routing then offers the next candidate for that job.
**The user edited it:** Roj says so and keeps the edited copy for `--undo`.
**History stays true:** the journal keeps its lines; only `roj forget` removes history.

### Conflicts

Roj finds five kinds.
It settles four by rule and can only show the fifth.

| Kind | Example | What Roj does |
|---|---|---|
| Same name in two collections | `test-driven-development` in Superpowers and in Addy Osmani's skills | Both register, because a name includes its source. |
| Two skills for one job | Three registered skills all do tests-first | `[prefer]` names one per job and routing loads one per job. `roj add` reports the overlap and asks which to prefer. `roj doctor` lists jobs with several candidates and no preference. |
| A skill with its own start rule or hooks | A collection's rule tells the agent to check its skills first | Roj registers skill files only and installs no hooks. The move from the old tool retires a start rule that would compete with `/roj`. |
| The same skill in two scopes at different commits | A project pins an older commit than the machine | The project's pin applies inside the project. `roj list` shows both. |
| Two skills with opposite instructions | One says commit after every step, another says never commit without asking | Roj cannot read meaning, so no program check detects this. The plan step shows which skills load together and a playbook fixes their order. Where two disagree, the agent says so and asks. |

## 5. Routing, playbooks and run modes

### Routing

`roj route` ranks over the name, description and job of every registered skill and tool (BM25 text match, offline), then lifts skills used in this project, weighing the outcome of those runs (done lifts most, partial less, dropped lowers), and skills the manifest prefers.
It returns at most five candidates, each with a reason, a playbook when one fits and the next command.
It can answer `none_fits`.
Skills the need names are the whole plan instead, and `--refresh` first updates the followed sources (ADR-0045).
A Jira ticket in such a need is read before them (ADR-0056).
See ADR-0013.

With a lookup set for the profile, a problem, or any need that asks for the wiki, starts the plan with a `known-fix` step: a search of the person's own wiki through a registered tool (ADR-0046).
Route names the step and searches nothing itself, so it stays offline.

With a wiki of the person's own, a folder of Markdown files, the same requests also get its five best sections (ADR-0047).
A need that names one of the profile's wikis, such as "check in pst wiki", searches that one; other wikis' pages come apart, and only when it has none (ADR-0054).
That search runs inside `roj route`, on this computer, so it needs no yes and no network; the skill then opens at most three pages.
The AI in the person's chat can write a search line for each page, the words people type for it; Roj checks and keeps them and ranks the pages by them too (ADR-0048).

A question that only asks what the wiki says needs no plan: the skill hands it to an agent on a small model, `roj-wiki`, which searches, opens the page whole and answers (ADR-0051).
When no page answers it, the question goes through route after all, so a lookup's search of the live wiki is still offered when the words ask for the wiki; `/roj-wiki` ends at the agent's answer.

Such a folder can also be a copy of one Confluence space, which `roj wiki update` makes when the person asks (ADR-0049).
Route says when the copy is over a week old, and leaves it out once it is over 45 days old.

The list is short on purpose and never forced.
Other tools' measurements show why: scoring every skill against every prompt sent 17 of 32 unrelated prompts to a skill in one published test.
The agent picks from the list, says why, and may answer with no skill.

### Jobs and preferences

A **job** is a role such as `brainstorm`, `debug`, `tdd`, `simplify`, `verify` or `review`.
A playbook names jobs.
The manifest says which skill does each job:

```toml
[prefer]
brainstorm = "superpowers/brainstorming"
tdd        = "superpowers/test-driven-development"

[profiles.work.prefer]            # only while the profile is work
brainstorm = "team-skills/soundboarding"
```

Order: **the project's own file, then the profile, then the general pick, then the starter pack.**
A profile's pick replaces the general pick for the jobs it names; other jobs keep the general pick.
A skill registered only at work can be named only there, and other machines never look for it. `roj doctor` names a preferred skill that is not registered on this machine.
See ADR-0016.

A job whose own skill is not registered takes the best text match, or nothing.
`roj route` and `roj doctor` then say which skill is missing, what stands in and the command that adds it, and route says the same of a known collection the request names (ADR-0058).

### Run modes

| Mode | When | Shape |
|---|---|---|
| **Direct** | A small job in the project: at most two source files and their tests | One-line plan, the agent follows one skill in the chat, or two for a code change (tests first, then `simplify`), and runs the project's checks. No ledger. |
| **Playbook** | A job that needs a design, touches several parts or has an unclear cause | A plan, a ledger on disk, steps run in the chat in order. |
| **Crew** | A chain with a step that reads or changes many files | The playbook, with a subagent for each such step that reads it from the ledger first. |

Crew mode uses the Agent tool in Claude Code and the task tool in Copilot.
Where a host has no subagents, the same playbook runs in the chat.

### Playbooks

A playbook is a TOML file: a name, when it applies, and steps.
A step names a job, may be run by a crew subagent, and may end with a gate that stops and shows proof.
Six are built in: `idea`, `feature`, `bug`, `refactor`, `review`, and `feedback` for comments someone left on the person's change ([ADR-0057](adr/0057-comments-received-are-a-kind-of-their-own.md)).
A user can add or change playbooks in a `playbooks` folder.
See [tech-spec.md, chapter 4](tech-spec.md#4-playbooks).

## 6. Plan, ledger and checks

### The plan step

After the shortlist and before loading or running anything, the skill writes the plan: the jobs in order, the skill or tool for each, what the run will touch, whether any step acts outside the machine and how the result will be checked.
See ADR-0009.

### When Roj waits

| Situation | Behaviour |
|---|---|
| One skill, touches only the project | A one-line plan, then the work starts |
| A chain, or a crew run | The plan is shown and Roj waits for a yes |
| A step that signs in, sends, pays or deletes | Roj always waits, whatever the setting; a push, an upload or a message is one, also when the user's own words asked for it |
| A search of the person's wiki for a known fix | Roj always waits, because words of the problem leave the machine |
| A handoff to Infinitary | Roj always waits |

The setting `ask = "chains"` (default; `never`, `always`) moves the first two rows only.

### Run states

![State diagram of a run: planned, approved, running, checking, done and stopped.](diagrams/run-states.svg)

A run can also end `stopped` with a reason.
The ledger records each change of state with its time.

### The ledger

The plan becomes the run ledger: one Markdown file holding the user's words, the plan, the state of each step and the proof each step gave.
It lives outside the chat so a run continues after a compaction, a crash or a new chat, and each subagent reads its step and the user's words from it.
A one-skill request writes none.
Closed ledgers are kept for 30 days by default and then pruned by `roj forget --closed`.
A search for a known fix keeps the tool's output only while it runs: once the step or the run ends, titles, links and the verdict take its place (ADR-0046).

### Brainstorm first, for an idea

When a need is an idea with no clear approach, or the user asks (`/roj brainstorm: ...`), the `idea` playbook runs two jobs before the plan: `brainstorm`, then `plan`.
The brainstorm reads the project, asks one question at a time (the first is who has the problem and what they do today), lays out approaches with what each gives up, lets the user pick, and writes a short design that ends by naming the smallest first version.
The design is saved in the ledger and the plan step reads it.
A brainstorm changes no code and runs no tool that acts outside the machine.
"Just plan it" skips it.
The default skill is Superpowers' `brainstorming`; a profile can name another.

### Review a plan on a page

The user can answer a plan with `page`.
Roj writes the plan as one HTML file beside the ledger (`roj ledger page`), opens it with the registered `lavish-axi` tool and reads back the user's notes, each tied to the part marked.
Roj changes the plan in the ledger, redraws the page and asks again.
The page is a view; the ledger stays the record.
Where the tool is missing, nothing breaks: the plan stays in the chat and `page` is not offered.
Roj uses the tool's local review only; publishing a page outside the machine is a step that asks first.
Only "go" starts the run.
See ADR-0010.

### Checks: tests, formatting, linting

Tests, formatting and linting are each project's own commands, listed under `[checks]` in the project's `roj.toml`:

```toml
[checks]
format = "cargo fmt --check"
lint   = "cargo clippy -- -D warnings"
test   = "cargo nextest run"
```

`roj setup` proposes them from the project's files (a Makefile, a manifest) and the user confirms.
A verify step runs them with `roj check`, saves the output in the ledger as proof and stops the run if one fails.
A check that itself starts a tool marked as acting outside the machine makes its step such a step, so it waits for that step's yes (chapter 7).
They are commands, not skills, because a formatter gives the same answer every time and costs no tokens; a skill is advice a model may follow or skip.
Writing tests first and review stay skills.
A project's own gate with no AI step is run by Roj, not replaced.

## 7. Tools and tool collections

A **skill** is instructions.
A **tool** is a command the agent runs, such as `chrome-devtools-axi` or `gh-axi`.
Roj lists both, so one request can use both.

```text
$ roj tool add chrome-devtools-axi --use "drive a browser: open a page, click, fill a form"
$ roj tool add lavish-axi --use "review a plan or a design on a page" --install "npm install -g lavish-axi"
```

- **Registered, never installed.**
  Roj records that a program exists and what it is for.
  It installs and updates no program but itself, and only when you run `roj upgrade`.
  An entry can carry an install hint, and `roj doctor` prints it when the tool is missing.
- **Read when chosen.**
  The agent reads the tool's own help only when Roj picks it, so a tool adds nothing to a chat until then.
- **Acting outside asks first.**
  A tool or a plan step marked as acting outside the machine always waits for a yes.
- **No passwords.**
  Roj stores no password and types none.
  A sign-in uses the browser's saved sign-in, or stops for the user to type.
- **Listed per machine.**
  A computer lists the tools installed there.

### Tool collections

A repository can bring tools and scripts beside skills, pinned at one commit:

```toml
# tools/pr-checks.toml, in a collection you registered
name    = "pr-checks"
use     = "list the failed checks of a pull request"
run     = ["bash", "scripts/pr-checks.sh"]
outside = true            # it reads GitHub
```

A script is stored at its pinned commit, shown on update and never run on add.

### Running a tool: `roj run`

Every call, from a terminal or through `roj mcp`, passes the same three checks:

1. Roj resolves the name.
   A name that is not registered is refused.
2. For a script, Roj checks that the user allowed this exact version (`roj tool allow`).
   A changed script asks again.
3. For a tool that acts outside the machine, or a step the plan marks as acting outside, Roj checks that the run's ledger holds a yes for the step.
   The yes counts for the one tool the step names, and a mark in the machine's or the project's `roj.toml`, or in a collection's entry, counts for every entry of that tool.
   Roj looks at the plan once more right before the start, and no command can change it until the tool has started.
   A search for a known fix also starts only while its step is running.

Then Roj starts the tool with the arguments as given, with no shell in between; the tool's output and exit code reach the agent unchanged.
On success Roj adds a line of its own only where the run's name picked the profile, on standard error.
A capped copy of the output goes to the ledger, and each call writes a new snapshot of the run with that tool's count raised, keeping one tools entry per tool.
See ADR-0017.

| Kind | Where it lives | What Roj does |
|---|---|---|
| A program such as `chrome-devtools-axi` | On the machine, put there by its own installer | Registers and runs it. Never installs or updates it. |
| A script in a collection | In the skill store, pinned at a commit | Holds it, shows what changed on an update, runs it after the user's allow. |

### Jira tickets: two reads

`roj run` passes any arguments on, so a yes to read a ticket would also let the same tool change one.
`roj ticket read <KEY>` and `roj ticket sprint` start a registered jira-cli with arguments Roj builds: one ticket by its key, or the person's tickets in the open sprints.
That tool acts outside the machine in every call, however it is registered.
Their plan step waits for the yes like any outside step, and `roj run` and `roj check` refuse it.
The ledger keeps only the keys.
See [ADR-0056](adr/0056-jira-tickets-by-two-reads.md).

### Three limits

- **Roj runs commands.
  It is not an MCP client.**
  It connects to no MCP server and copies no tool's abilities. `chrome-devtools-axi` already wraps an MCP server as a command, and Roj runs that command.
- **A script waits for an allow.**
  A script runs with the user's rights.
  Roj never runs one on add.
  The user allows each version once.
- **Roj cannot block every start.**
  An agent with a terminal can still start a program itself, and then nothing is checked or recorded.
  The host's own permission prompt is what blocks.
  Roj's own skill uses `roj run` for the record and the check; it is never required.

A related limit on the yes: the ledger's `approved` state is a record the skill writes after the user says yes.
Roj cannot hear the user.
The setting `[safety] approve = "tty"` makes `roj ledger approve` ask on the terminal itself and refuse where there is none.

### Costs

The engine starts other programs, which is new code to get right on three systems.
A script needs its shell: its entry names the interpreter, and on Windows both Git Bash and WSL Ubuntu have `bash`.
A tool with many calls, such as a browser, gets one tools entry per run, and each call writes a new run snapshot with its count raised.

## 8. Memory, profiles and preferences

### Why a journal and a ledger

The **journal** is long-term memory across every run: one line each time skills or tools are chosen.
It is how Roj remembers which skills were used with Claude on personal projects and with Copilot on work projects.
Routing reads it to prefer what worked in this project, and `roj stats` reads it to show skills never used.
Without it Roj could not answer "what did I use here last time", and every skill would rank as if new.

The **ledger** is working memory for one run.
Without it a three-step run that loses its chat would start over, or skip a step with nobody noticing.

| File | What it holds | Without it |
|---|---|---|
| `journal/<profile>.jsonl` | One line per use: when, project, host, profile, kind, need, playbook, mode, skills, tools, how a search for a known fix ended, whether a page of the own wiki fitted, outcome | No memory; every skill ranks as new |
| `wiki/<profile>/<name>.jsonl` | The index of a folder of pages: titles, headings and words, on this computer only | Made again at the next search |
| `wiki/<profile>/<name>.lines` | The search line of each page, with the version it was written for; a copy of a Confluence space keeps them in its own repository | An AI writes them again |
| `wiki-copies/<profile>/<name>/` | The copy of a Confluence space: its pages as Markdown, on this computer; the same files are in the person's private repository | Copied again by the next `roj wiki update` |
| run ledger (Markdown) | The words, the plan, the state of each step, the proof | A run cannot continue after a compaction or a crash |
| `roj.toml` | Sources, skills, tools, preferences, the wiki lookup, the folders and copied spaces of the own wikis, advisers, checks, profile, stores, plan review tool, the ask setting | The same setup could not be rebuilt on another machine |
| `roj.lock` | Exact commit and content hash of each skill | A skill could change without telling you |
| skill store | Skill files, a collection's tool scripts and the untouched copy of each as installed | Every skill would sit in every host's folder |
| `playbooks/*.toml` | Named chains of jobs | Multi-step work re-invented each time |
| four notes files | The user's own preferences | Advice would come from Kun's notes only |

The journal is kept until the user prunes it with `roj forget`.
On a sync profile, `roj forget` records a forget rule that every machine applies to its own file when it next syncs, and pushes, but the private repository's Git history keeps the lines.

### Profiles keep work and personal apart

A profile is a name such as `work` or `personal`, and the user can add others. `roj setup --profile work` sets a machine's profile; a project's `roj.toml` can name a different one.
Each profile has its own journal.
Routing reads only the current profile's journal, so what was done on personal projects never ranks a skill at work. `roj history` shows the current profile, `--profile personal` shows another and `--all` shows each under its own heading. `roj forget --profile work` removes one profile's history and nothing else.
A run stays in the profile that made its plan: loading a skill, running a tool or ending a search for it from another profile is refused.
Where nothing sets a profile, a command that names one wiki or one run works in the one profile that has it, and its answer names that profile.
See ADR-0014 and ADR-0050.

### Three stores, one per profile

| Store | Where the profile's journal is kept | Cost | Default |
|---|---|---|---|
| `local` | The machine's data folder; nothing leaves the machine; no account | Other machines do not share it | **New users** |
| `sync` | A private Git repository the user names; every machine with that profile shares one history | One repository and a sync step | Chosen per profile |
| `project` | `.roj/journal.jsonl` in the project, shared with every machine and teammate | Roj writes `.roj/.gitattributes` (`journal.jsonl merge=union`, and `forget.jsonl merge=union` for forget rules) so branches that both append do not conflict; lines become part of the project's history, visible to everyone who can read it | Chosen per project |

```toml
# the user's roj.toml on each machine
[profiles.personal]
memory = "sync"
remote = "github.com/<you>/roj-memory"   # private

[profiles.work]
memory = "local"
```

```toml
# one project's roj.toml, only if its team wants it
[memory]
store = "project"
```

How sync works: Roj uses the installed Git and the sign-in the machine already has, and stores no token.
A journal only gains lines; each line is a full snapshot of its run and each machine appends only to its own file (`roj forget` removes lines only from its own machine's file and leaves a rule for the others), so a merge keeps every run once, at its latest snapshot.
It runs at the end of a run and on `roj sync`, and is skipped offline.
Sync is switched on per profile and never by default, so a work profile can stay `local` and work project names stay on the work computer.
Roj creates no hosted repository; the private repository is created once, outside the product, after the user's click in piece 6, and `roj sync` says so if it is missing.
Sync carries the profile's journal and the user's notes; it does not sync `roj.toml`.
A project store takes only the runs its own project planned: Roj finds a plan from every folder, and another project's words would be shared with this one's readers.
See ADR-0015 and [tech-spec.md, chapter 5](tech-spec.md#5-memory-stores-and-sync).

### The wording

User-facing text says "personal projects" and "work projects".

## 9. Advice and the user's own notes

### Now: ask Kun

`roj add kun` registers Kun's public repository (`kunchenguid/kun`) at a pinned commit.
Roj copies none of his notes.
At the plan step, when a need has more than one sound technical direction, the skill reads his notes and adds "Kun's take" to the plan.
Each point names its heading in his `OPINIONS.md`, its evidence link and the date of the copy, and Roj's own recommendation stays separate and says where it differs.
The user can ask directly: `/roj ask kun: one program or two?`.

Advice is never an instruction.
Roj runs no step from an adviser's notes that installs, sets up or sends anything.
The repository has no licence, so Roj only points at it.

### The user's own notes (piece 11)

| File | In Kun's repository | In the user's notes |
|---|---|---|
| `ENTRY.md` | A router with no knowledge in it: classify the ask, follow a recipe | The same, for the user's own work |
| `OPINIONS.md` | Opinions under themes; heading is the claim; evidence links; no dates | The heading is the user's preference, with a date and the journal runs behind it |
| `TOOLS.md` | A name, link, what it is, what it solves, how to use it | Built from the tool list and what the user said about each |
| `VOICE.md` | A style profile for writing as him | How the user likes answers written; used only in the user's own chats |

The files sit in the **root of the place a profile's memory is kept**, beside its `CLAUDE.md` or `AGENTS.md`.
There is no notes folder.

| Where a profile's memory is kept | Where the four files sit | Beside |
|---|---|---|
| `sync`: a private memory repository | Its root | Its `AGENTS.md` or `CLAUDE.md`, which gains one line that points an agent at `ENTRY.md` |
| `project`: the project keeps its memory | The project's root | The project's own `CLAUDE.md` or `AGENTS.md`, which Roj does not edit; the first profile to write owns the files and another profile is refused |
| `local`: this machine only | The profile's folder in the machine's data folder | Nothing; `/roj advise` reads them by path |

One profile per memory repository: two profiles never share a root.
A project store holds every profile's journal, so the first profile to write there owns the notes, named in each file's mark line.
Roj overwrites nothing: it marks the files it writes with a first line, and if a file of that name exists without it, Roj stops before writing anything and says so.

The user says a preference and Roj writes it down (`/roj note: one small pull request per change`, `roj note`). `roj learn` reads this profile's journal and proposes lines, such as "For bug, I choose superpowers/test-driven-development over addy/test-driven-development, which my settings name", each with the run ids behind it; the user names the ones to keep, and nothing is written without a yes. `/roj advise` (`roj advise`) answers from the user's notes first, names the lines it used, then adds Kun's take and says where it differs. `VOICE.md` is read only when writing as the user.
The journal records every choice and every override from the first release, so the notes start with real history.
See ADR-0018.

## 10. Hosts and the optional start line

`roj setup` detects the hosts on a machine and writes the `roj` skill to the fewest folders that reach them all.
These are the first places to talk to Roj, and the list is meant to grow: a host is one entry in `roj setup` (a folder to write the skill to, the MCP mode, or a skill to upload), and adding one changes no other part.
Rows are from each vendor's documentation as read on 9 December 2026, and the Claude Duet row on 15 to 17 December 2026; a status that names an app version was tried on 26 December 2026.

| Host | Reads the skill from | You type | Runs `roj` | Crew | Status |
|---|---|---|---|---|---|
| Claude Code (terminal, VS Code and JetBrains plugins) | `~/.claude/skills` | `/roj` | Bash tool | Agent tool | Documented |
| Claude Desktop, Code tab | `~/.claude/skills` | `/roj` | Bash tool | Agent tool | Documented |
| Claude Desktop, chat tab | none: Anthropic documents personal skills for the Code tab only | Ask in words | Through `roj mcp`, which `roj setup` adds to `claude_desktop_config.json`; only tools that stay on the machine run there | none | Tried on 26 December 2026 with Claude Desktop 19.39161 on Windows 11: the chat tab started `roj mcp` and called `route` and `load`, each after a yes; `/roj` is not a command there |
| VS Code Copilot, agent mode | `~/.copilot/skills`, `~/.agents/skills` and, in Local sessions, `~/.claude/skills` | `/roj` | Terminal tool, asks once per command | Task tool | Tried on 26 December 2026 with VS Code 1.151 on Linux: agent mode finished a bug fix with the skill and the program only; the chat menu lists `/roj` once |
| VS Code Copilot, ask mode | same | `/roj` | Cannot run commands | none | Roj says to switch to agent mode |
| JetBrains Copilot | `~/.agents/skills` | `/roj` | Terminal tool, asks to confirm | Subagents | Tried on 26 December 2026 with IntelliJ IDEA 2026.3 and plugin 1.23.1 on Windows 11: does not work on Copilot Free, where the plugin keeps skills off and asks for Copilot Pro. Untested on a paid plan |
| Codex | `~/.agents/skills` | `$roj` | Shell tool | Subagents | Tried on 26 December 2026 with Codex 0.180 on Windows 11: lists the skill once and finished a bug fix |
| OpenCode | `~/.agents/skills` | `/roj` | Shell tool | Varies | Tried on 26 December 2026 with OpenCode 1.19 on Windows 11: lists the skill once and finished a bug fix |
| Gemini CLI | `~/.agents/skills` | Not tried | Shell tool | Varies | Gemini CLI 0.74 lists the skill once on Windows 11; no request was possible, because Google stopped serving it to personal accounts on 18 June 2026. A paid API key is untested |
| Junie | `~/.agents/skills` | `/roj` | Shell tool | Varies | Folder documented; untested |
| Claude Duet | the user's Claude account: the `call-roj` plugin from Roj's marketplace, or `roj setup` writes `call-roj/SKILL.md` to a folder to upload | "call Roj" | It does not: it messages a Claude Code session named `roj`, which does (chapter 11) | none | A call from Duet through this skill is untested |

Where `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` or `GEMINI_CLI_HOME` moves an app's folder, the app reads none of the folders above.
Roj then writes the skill and the agent files where that app looks: `skills` in the folder that the first two name, and `.agents/skills` in the one that `GEMINI_CLI_HOME` names.
See [ADR-0062](adr/0062-the-skill-follows-a-moved-folder.md).

#### The four points settled

Read from the vendors' pages on 14 December 2026; points 1, 2 and 3 were tried on 26 December 2026.
A point they do not settle is not claimed.

1. **Does VS Code list the skill twice when it sits in two folders?
   Not where you use it.**
   With `roj` in `~/.claude/skills` and `~/.agents/skills`, VS Code 1.151 on Linux showed `/roj` once in the chat menu and once on the Skills page, in both the Copilot and the Local harness.
   The Skills page named `~/.agents/skills` as its folder.
   Only the list behind the command "Chat: Configure Skills" showed two rows, one per file.
   VS Code's agent skills page says "both skills appear on the Skills page"; that is not what this version did.
   Roj writes both folders: `~/.agents/skills` is the folder the default Copilot harness reads once the Local harness is removed in February 2027, and the other hosts above read it too.
2. **Which folders does JetBrains Copilot read?
   On Copilot Free, none; on a paid plan, not documented.**
   With `roj` in `~/.agents/skills` and a Copilot Free account, plugin 1.23.1 listed no `/roj`, and its `/env` command answered "No skills loaded."
   Its Enable Skills setting was off and locked, with the words "Not available on the Free plan. Upgrade to Copilot Pro to use this feature."
   GitHub's agent skills page does not mention that limit.
   It says personal skills live in `~/.copilot/skills` or `~/.agents/skills` and work in "Agent mode in Visual Studio Code, Visual Studio, and JetBrains IDEs", with support depending on the plugin version.
   No page names the folders for JetBrains and none says it reads `~/.claude/skills`.
   Roj writes `~/.agents/skills`, which the documents do name for it.
   A paid plan with the skill in each folder, one at a time, would settle it.
3. **Does Claude Desktop's chat tab accept the local MCP server?
   Yes.**
   The MCP project's guide for local servers has Claude Desktop read `claude_desktop_config.json` (`~/Library/Application Support/Claude/` on macOS, `%APPDATA%\Claude\` on Windows, `~/.config/Claude/` on Linux) with an `mcpServers` object of `command`, `args` and `env`.
   Anthropic's own support page presents extension bundles as the easier route and does not mention that file.
   `roj setup` writes the documented entry.
   With that entry, Claude Desktop 19.39161 on Windows 11 started `roj mcp` in a chat, asked before each tool, got the bug playbook from `route` and the first skill from `load`.
   That chat stopped at a plan, so `done` and `run` were not reached.
   It started the server in its own install folder, so Roj records such runs under `no-project`.
4. **Where does Copilot read personal skills when VS Code is connected to WSL?
   Not documented, but observed.**
   The pages never mention remote windows.
   On a Windows 11 VM with VS Code 1.150, the WSL window listed `/roj` from the WSL home's `~/.agents/skills` with the Windows copy removed, so each side reads its own home.
   Both copies present showed `/roj` once.
   `roj setup` finds such a home by the `.vscode-server` folder the VS Code WSL extension creates.
   Whether the WSL window also reads the Windows home is not settled.

Why a skill and not a prompt file: VS Code prompt files run only in the Local harness, which Microsoft removes by February 2027.
A skill gives `/roj` in the default Copilot harness and needs neither MCP nor Copilot CLI.
A company policy named `ChatStrictPluginOnlyCustomization` blocks personal skills; if it is set, only a plugin would survive, and Roj can be packaged as one later.

### The optional start line

Every agent reads instruction files at the start of each chat, some from the project and some that are the person's own, for every project.
The start line is one sentence Roj can write into the person's own file:

```text
For any task a skill or tool could help with, run /roj first.
```

Without it, Roj starts when the user types `/roj`, or when the agent matches the words to the skill's description, which is not reliable.
With it, the agent asks Roj unprompted in every chat.
It is optional because it adds a sentence to every chat and two such rules compete: it replaces any other always-on start rule. `roj setup --start-line` writes it; it is off by default.

| Host | The person's own file | Status |
|---|---|---|
| Claude Code | `~/.claude/rules/roj.md` | Seen reaching the model in Claude Code on Linux, 31 December 2026 |
| Copilot in VS Code | `~/.copilot/copilot-instructions.md` | A chat in VS Code on Windows 11 ran `/roj` first because of it, 31 December 2026 |
| Copilot in JetBrains | `~/.config/github-copilot/intellij/global-copilot-instructions.md`; on Windows below `%LOCALAPPDATA%` | Documented for macOS and Windows; untested |
| Codex | `~/.codex/AGENTS.md`, and `AGENTS.override.md` beside it when that one holds your text | Seen reaching the model in Codex 0.180.0 on Linux, 2 January 2027 |
| Gemini CLI | `~/.gemini/GEMINI.md` | Seen reaching the model in Gemini CLI 0.74.1 on Linux, 2 January 2027 |
| OpenCode | `~/.config/opencode/roj.md`, named in the `instructions` of its config | Seen reaching the model in OpenCode 1.19.6 on Linux, 2 January 2027 |
| Junie | `~/.junie/AGENTS.md` | Seen reaching the model in Junie 26.9.7 on Linux, 2 January 2027 |

Roj never adds the line to a project's file, because everyone who works on the project would get it.
It never makes a file that stops an app reading another rule of yours: OpenCode stops reading `~/.claude/CLAUDE.md` once it has a global `AGENTS.md`, so there the line goes another way.
Where OpenCode reads the line in `~/.claude/CLAUDE.md` already, because Roj up to 0.2.1 wrote it there, `roj.md` is left out, so OpenCode reads it once; with `OPENCODE_DISABLE_CLAUDE_CODE` or `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT` on, it does not read that file and gets `roj.md`.
Where a project's file still holds a line of Roj up to 0.2.1 beside one of your own, setup names it and how to take it out.
Where `CODEX_HOME`, `JUNIE_HOME`, `XDG_CONFIG_HOME`, `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` or `GEMINI_CLI_HOME` moves an app's folder, the line goes in the folder it names, and in the usual one too while that is there.
See [ADR-0059](adr/0059-the-start-line-is-personal.md), [ADR-0060](adr/0060-the-start-line-hides-no-other-rules.md), [ADR-0061](adr/0061-the-start-line-follows-a-moved-folder.md) and [ADR-0062](adr/0062-the-skill-follows-a-moved-folder.md).

### Windows

At work, Roj runs in Git Bash or in WSL Ubuntu and needs no PowerShell.
Install Roj where the editor runs: Git Bash for VS Code on Windows, WSL Ubuntu for projects opened inside WSL.
Both can have Roj at once, each with its own skills and journal.
In WSL, a Linux Roj keeps skills in the WSL home folder and an editor on the Windows side does not read them; `roj doctor` names the system Roj runs as and each host folder it found.
Commands sent to the terminal are one plain command per call, with no shell syntax.
See [tech-spec.md, chapter 8](tech-spec.md#8-releases-installation-and-test-computers).

## 11. The Infinitary bridge

Roj works inside one chat.
Infinitary runs work across sessions, worktrees and computers.
Each reaches the other through a command that already exists, so neither needs a new service.
Infinitary's lead agent is called its first mate.

![Diagram: how your words go from your own chat to Infinitary and the answer comes back.](diagrams/infinitary-bridge.svg)

**Chat to Infinitary.**
When a job needs several sessions or parallel work, a pull request through review and merge cards, hours of running or more than one repository or computer, `/roj` offers a handoff: it sends the user's words, unchanged, with `infinitary-axi say` and returns the reply line.
It also hands off when the user says so ("ask the first mate").
It never hands off without a yes, whatever the ask setting, because the handoff acts as the user and spends their allowance.
It keeps no copy of Infinitary's tasks: status is read live with the same command.
The handoff job points at the thin skill that `infinitary-axi setup` already writes, and adds no second copy: `roj handoff check` names its file.

**Claude Duet to Roj.**
Claude Duet runs in the cloud and has no terminal, so it cannot run `roj` or `infinitary-axi`.
It can message a Claude Code session on the user's computer.
The account skill `call-roj` comes from the `roj` plugin marketplace in Roj's repository (the offline way is `roj setup --host claude-duet --dir`, which writes the same file).
It tells Duet to message the user's own session named `roj`, on the computer where the first mate lives, with `/roj ask the first mate:` and the user's words unchanged.
In that session the handoff above runs as from any chat, and the user's yes to Roj's plan comes back through Duet.
Roj cannot tell the user's answer from Duet's own, so the skill forbids Duet to answer a plan, also in a routine or under a standing rule.
No address is opened on the internet, and `roj mcp` stays local.
See ADR-0039.

**Infinitary to Roj.**
With the "Global instructions and skills" switch on, Infinitary lists skills from `~/.agents/skills` and `~/.claude/skills` to each crewmate; the `roj` skill lands there through `roj setup`.
A crewmate runs `roj route` like any other host and the journal records host `infinitary`.

**Limits.** `infinitary-axi` is for the person and refuses a crew, by design, so the handoff is one-way from the user's own chats.
Inside a crew task, which `roj handoff check` reads from the task key its shell carries, the handoff is switched off.
The bridge is for the computer where the first mate lives and is not offered anywhere else.
`roj handoff check` finds the command on the path or in the app's own folder, and offers only while Infinitary is open on the first mate's computer, where its local door has written its address file.
It rests on `infinitary-axi` as documented for one app version, so piece 8 first reads the installed copy of the documents and the user tries one handoff.

See ADR-0019.

## 12. Voice

Status: built as a separate Mac program, `roj-voice`, in its own workspace (decision 4, ADR-0020, ADR-0042).
`roj` itself has no voice and starts no model.

### What exists today

| Host | You speak | It speaks back | Wake phrase | Where the audio goes |
|---|---|---|---|---|
| Claude Desktop and phone app | Voice mode, hands-free, and dictation | Yes | None | The vendor's servers; recording deleted by default |
| Claude Code | `/voice` dictation, hold or tap a key | No | None | The vendor's servers |
| VS Code built-in dictation | Yes, in chat, the agent window, the editor and the terminal | No | None | Stays on the machine; transcript may be tidied by a Copilot model |
| VS Code Voice Mode, experimental | Yes, hands-free | Yes | None | A hosted service; closed to Copilot Business and Enterprise seats |
| VS Code Speech extension | Yes | Yes, read aloud | "Hey Code" | Stays on the machine |
| JetBrains Copilot | Dictation, in public preview since 17 November 2026 | No | None | Stays on the machine |
| macOS Dictation, Windows voice typing | Into any text field | No | None | Depends on the system |

Read from vendor documentation on 10 December 2026.
Employer settings for dictation and preview features were not checked.
No host answers to a name the user chooses; the only wake phrase anywhere is "Hey Code" in the VS Code Speech extension.
At work, voice is dictation only.

### How a spoken request reaches the skill

Dictation types words into the chat.
A typed slash command is the one sure route to a skill, so the `roj` skill's description carries its spoken name and the agent starts it when the user says "Roj, plan this".
This works from the first release in any host that has dictation.

### What a voice of its own is made of

![Diagram: the parts of the separate Roj voice program.](diagrams/voice-parts.svg)

Parts 1, 2 and 4 exist as open tools for macOS, Windows and Linux.
Part 3 was the open question, what does the thinking and who pays; the table below holds the answer and the listener section the pick.

| What does the thinking | What you pay | Finding |
|---|---|---|
| The host's own voice feature | Nothing new | Gives no wake name; at work it is dictation only |
| The user's own agent, started by the listener | Draws on the plan's limits | The vendor's rules for scripted use changed three times in 2026 |
| An API key | A second, metered bill; one live voice model is priced at about $3 an hour of talk | No Anthropic speech API; a second vendor or local models would handle audio |

### The listener

`roj-voice` is its own Cargo workspace in `voice/`.
It links no `roj` crate and has its own lock file, `deny.toml` and macOS gate job; the root gate and release files do not change.
It is Mac only: at work voice stays dictation into Copilot Chat.
Its native code comes from `sherpa-onnx-sys`, which downloads the speech library's archive while building; `docs/voice.md` says how to build and install it.

| Stage | What it does |
|---|---|
| Listen | `cpal` reads the microphone at 16 kHz mono; the zh-en 3M int8 keyword spotter listens for the wake phrase (default "First Mate", threshold 0.3, boost 1.0); a chime plays on a wake |
| Request | The Silero detector ends the request after 0.8 s of silence or 30 s; Parakeet TDT 0.6B v2 int8 turns it into text on the Mac; no audio is kept |
| Think | One long-lived `claude -p` in stream-json mode, the user's own Claude Code and sign-in, never `--bare`, with `ROJ_HOST=voice` and a prompt asking for short spoken answers; Manual permission mode |
| Ask | A permission prompt is read aloud. `roj route`, `roj load` and `roj done` are pre-allowed so a spoken /roj journals (`roj done` also pushes the journal to the user's own sync repository when the profile syncs); for a tool that only touches the user's files (an edit of Claude, SSH, Git, login or shell settings excepted) the answer is listened for, and anything but a clear yes, silence included, is no; for any other tool a spoken yes is never taken, only a typed one |
| Speak | The first sentence goes to the macOS `say` voice as soon as it arrives; the wake word stops the speech |
| Terminal | Typed lines join the same conversation and the replies print |

The wake log holds a time and the threshold that was met, nothing else.
The listener starts at login through a LaunchAgent, has its own microphone permission (its `Info.plist` is embedded in the program), and `roj-voice stop` ends it.

### The wake word

The wake word was fixed by test, not assumed.
A wake word needs enough sounds, a hard consonant and a word that rarely comes up in talk; nothing here is a name of a person.
"First Mate" has seven sounds.
Result on the zh-en spotter at threshold 0.3 (259 synthetic voices, 130 sentences that mention a first mate, 21.25 hours of LibriSpeech): wakes for 87% of voices in a quiet room and 56% with a second talker; 5 false wakes in 21.25 hours; wakes on 61% of the mention sentences.
"Hey First Mate" wakes for 78%, on none of the mentions, and had no false wake.
"Captain" woke 94 times in the same speech and "Okay Roj" proved little because the recordings never say Roj.
The phrase is a setting; docs/voice.md says how to change it.
Because Infinitary, the app that runs the author's coding agents, calls its desktop assistant the first mate, talking about it aloud near the Mac can wake the listener; "Hey First Mate" avoids that.
The wake word belongs to the listener only; the skill's description keeps the name Roj and lists the mishearings Raj and Rodge, so dictated requests still reach `/roj`.

### Kun's notes on voice

Voice input suits agents, because an agent tolerates rambling and rephrasing; typing stays better for precise code.
A voice model that cannot call tools loses almost all practical use, and a separate thinking model behind a talker breaks the conversation, so the first design speaks to the agent and does not put a separate talker in front of it.
These notes do not cover wake words, naming or voice at work.

### Voice and the terminal

`roj` in a terminal manages and reports; it does not chat.
`roj-voice` run in a terminal starts the same conversation as the voice does and takes typed lines into it; the model is the user's own Claude Code, started by `roj-voice`, never by `roj`.

## 13. The built-in set

A starter pack of twenty skills, one per job, and the four that those call, registered by `roj starter`, pinned and loaded only when chosen.
Each is fetched from its own repository.
Where collections overlap one is picked and the runner-up named.
The pack is fixed in piece 10, after the review comparison.
Beside the pack, the same command registers Roj's own collection whole; it is described under the table.

| # | Job | Skill | From | Why this one |
|---|---|---|---|---|
| 1 | Interview | `grill-me` | `mattpocock/skills` | Asks in rounds until every decision is settled, each question with a recommended answer |
| 2 | Brainstorm | `brainstorming` | `obra/superpowers` | One question at a time, you pick an approach, ends in a written design the plan step reads |
| 3 | Spec | `spec-driven-development` | `addyosmani/agent-skills` | Writes the spec as a file; Matt Pocock's `to-spec` needs an issue tracker |
| 4 | Plan | `writing-plans` | `obra/superpowers` | Has an explicit handoff to execution |
| 5 | Execute | `executing-plans` | `obra/superpowers` | Runs in one chat with a ledger, so it works without subagents |
| 6 | Execute with a crew | `subagent-driven-development` | `obra/superpowers` | A fresh subagent per task, then a review |
| 7 | Tests first | `test-driven-development` | `obra/superpowers` | The plan skills call it; Matt Pocock's 37-line `tdd` is the light alternative |
| 8 | Lean code | `ponytail` | `DietrichGebert/ponytail` | The smallest change that fully works, used after tests first on every code change; Addy Osmani's `code-simplification` only cleans up code that exists |
| 9 | Debug | `systematic-debugging` | `obra/superpowers` | Four-phase root cause; a close call with Matt Pocock's `diagnosing-bugs` |
| 10 | Review, giving | `ponytail-review` | `DietrichGebert/ponytail` | One pass, no subagents, no finding without a concrete case; runner-up Addy Osmani's `code-review-and-quality`; piece 10 compares the two |
| 11 | Review, receiving | `receiving-code-review` | `obra/superpowers` | Nothing else covers handling feedback |
| 12 | Verify | `verification-before-completion` | `obra/superpowers` | Evidence before any claim of done |
| 13 | Land | `finishing-a-development-branch` | `obra/superpowers` | Merge, pull request, keep or discard |
| 14 | Commits | `git-workflow-and-versioning` | `addyosmani/agent-skills` | The user's own commit skill wins when registered |
| 15 | Documents | `documentation-and-adrs` | `addyosmani/agent-skills` | Decision records and docs in one skill |
| 16 | Research | `research` | `mattpocock/skills` | Ends in a findings file with sources |
| 17 | Handoff | `handoff` | `mattpocock/skills` | Passes a session to the next one |
| 18 | Retro | `retro` | `mattpocock/skills` | Turns a session into improvements |
| 19 | Skill writing | `skill-creator` | `anthropics/skills` | Tunes a description with trigger tests; Apache-2.0 |
| 20 | Second opinion | `kun` | `kunchenguid/kun` | Has no licence, so Roj only points at it |

Four more skills come from the same repositories because the ones above call them.
They have no job of their own, and no playbook names them.

| Skill | From | Called by |
|---|---|---|
| `grilling` | `mattpocock/skills` | `grill-me`, whose own text is one line; `roj load` prints both |
| `writing-for-agents` | `mattpocock/skills` | `retro`, as its first step |
| `using-git-worktrees` | `obra/superpowers` | `executing-plans` and `subagent-driven-development`, to set up |
| `requesting-code-review` | `obra/superpowers` | The same two, for the reviewer's page of their last review |

No skill of the pack calls one that the pack leaves out.
`scripts/starter-names.sh` reads what each text names at the pack's commits, and a test holds the pack to that reading.
Some texts also name a skill they do their job without, and those stay out, each with its reason in that test: two of Addy Osmani's point to eight others for more depth, `executing-plans` to a list of what each app calls its tools, and `test-driven-development` to a page on testing texts for agents.

Roj's own collection, [rojcarranza/skills](https://github.com/rojcarranza/skills), comes with every install, whole, at the newest commit of its main branch.
Roj holds its address only; its skills are listed in that repository's README, so a skill added there needs no change here.
Installing Roj is the yes for it: `roj init` and `roj starter` register it without the trust question, also when the other collections are refused, and print its licence, scripts and size.
They also follow it (ADR-0045): the next `/roj` takes its changes, new and changed scripts included, without asking, until `roj add roj --no-follow`.
A computer that already has the repository keeps its name for it and its choice about following.

Roj's own files come with every install: the `roj` skill, the crew agent file, and the wiki helper with its `/roj-wiki` command.
A user's own skills stay in the user's repositories and register as usual.

Ponytail's coding and review skills are registered from source as they are, with nothing adapted.
The coding skill is the pack's pick for the `simplify` job: the feature, bug, refactor and feedback playbooks have that step once the code is written tests first, and a small bug or feature loads it right after the tests-first skill.
Its hooks and status band never come, because a second always-on rule set would compete with `/roj`.
Its other skills, audit and debt among them, come with `roj add ponytail` and are not in the pack.

## 14. The field

Star counts are from GitHub on 9 and 10 December 2026.

### Skill managers

| Project | Stars | What it does well | Adopted | Left |
|---|---|---|---|---|
| `vercel-labs/skills` (`npx skills`) | 42,965 | Installs to about 79 agents; lock file with commit and content hash; `use` runs a skill without installing | `roj try`; reading its lock file on import | Update reinstalls over local edits; needs Node 22; usage reporting on by default |
| `runkids/skillshare` | 3,654 | Go; three-way merge on update; audits a skill before install | The trust summary on add and update | Its wider scope: rules, hooks, plugins, dashboard |
| `sickn33/agentic-awesome-skills` | 51,236 | Local catalog, agent chooses, plan preview, choice recorded | The closest design to `/roj`; confirms the direction | A catalog of hundreds loaded as one bundle |
| GitHub CLI `gh skill` (preview) | n/a | Pins and records where a skill came from | Provenance on every skill | No merge; no Copilot CLI at work |
| `luongnv89/asm`, Claude Code `/skill-doctor` | 977 | Context cost per skill; rollback of an update | `roj stats` with cost; `roj update --undo` | n/a |

Of the managers read, only skillshare also merges; `npx skills update` reinstalls and drops local edits.

### Collections and orchestrators

| Project | Stars | How it routes | Adopted | Left |
|---|---|---|---|---|
| `obra/superpowers` | 335,460 | A start-of-session hook injects a rule to check for a skill before any reply; next-skill handoffs; a ledger because chat memory does not survive compaction; a subagent per task with an inline fallback | The handoffs, the ledger, the fallback | The hook; hooks are in preview in VS Code and can be switched off by policy |
| `mattpocock/skills` | 343,602 | `ask-matt`, a manual router that maps flows and reads the target skill before describing it | Skills you call orchestrate, skills the model calls hold the discipline | n/a |
| `addyosmani/agent-skills` | 123,791 | A decision tree by lifecycle phase; its hook is left off so two routers do not compete | One router only; jobs named by phase | A command per phase to remember |
| `kunchenguid/firstmate` | 9,453 | The first mate reads one instruction file and delegates; never does the work itself | The user's words carried to the crew unchanged; simplest path first | Separate sessions and worktrees, which Infinitary gives |
| `bmad-code-org/BMAD-METHOD` | 56,428 | One front door: a script builds a digest of every skill's phase and trigger; one skill routes from it | The engine-built index; one primary recommendation | The Python runtime and persona roles |
| `garrytan/gstack` | 143,058 | A root router skill costing about 103 tokens; only 10 of 65 skills on by default | One always-on entry; its published routing measurements | Routing that depends on hooks |
| `github/spec-kit` | 154,805 | Each step names the next in its front matter | Declared handoffs in playbooks | A fixed pipeline |
| `EveryInc/compound-engineering-plugin` | 26,386 | A manual help skill that recommends a command | Learnings written for the next run, as a later step | A hands-off pipeline as default |

### Three measurements that shaped the design

- **Skills often do not trigger on their own.**
  One vendor's tests found a skill was never invoked in 56% of cases.
  An explicit `/roj` does not depend on triggering.
- **A flat list costs every chat.**
  One report puts six routers at about 120 tokens against about 2,150 for 86 listed skills.
  Roj lists one skill.
- **Following a skill is not the same as a better result.**
  In one test a routed bug skill was followed in 80% of sessions against 3%, with no more bugs fixed.
  Roj records outcomes so the user can prune.

### Rust tools built from the same parts

| Project | Stars | What it is | What Roj takes |
|---|---|---|---|
| `openai/codex` | 137,866 | A coding agent rewritten from TypeScript to Rust | Two of the same libraries: `bm25` for search, `rmcp` for MCP |
| `astral-sh/uv` | 93,167 | A Python package manager | Calls the installed `git`, releases with `dist`, signs its Windows files |
| `jdx/mise` | 36,942 | A tool version manager | `mise mcp` is a command-line tool with an MCP mode on `rmcp` |
| `jj-vcs/jj` | 32,850 | A version control tool | A plain release matrix on GitHub's own runners |
| `eljulians/skillfile` | 186 | A skill manager in Rust with a lock, pins and local edits kept as patches | The closest tool; its Windows file is 4.73 MiB with nearly this stack |

No Rust tool was found that combines pinned fetching, a three-way merge with undo, offline routing and MCP tools in one program.
The parts are well used; the product is new.

### Voice projects

| Project | Stars | What it does | What to take |
|---|---|---|---|
| `cjpais/Handy` | 42,046 | Offline dictation into any app on macOS, Windows, Linux | The most adopted shape; works with every host today |
| `OpenWhispr/openwhispr` | 12,981 | The same, with a second hotkey to an assistant | Dictation plus an assistant key is enough for many |
| `mbailey/voicemode` | 1,507 | Two-way voice for Claude Code as an MCP server | The nearest thing to a voice mode in Claude Code; needs MCP |
| `heardlabs/heard` | 1,656 | Speaks a short summary when an agent finishes or needs approval | Spoken status with no listening |
| `ethanplusai/jarvis` | 1,062 | A voice assistant driving one long-lived headless Claude Code | The one adopted example of a named companion; Mac and Chrome only; personal-use licence |
| `huggingface/speech-to-speech` | 13,985 | A whole local loop: listen, think with a small open model, speak | Its thinking model is small |
| `dscripka/openWakeWord` | 3,005 | A wake word library trainable on a phrase | The open route to a custom wake word; models English only and not for commercial use |
| `ggml-org/whisper.cpp` | 56,079 | Local speech to text | The default listener for a native companion |
| `hexgrad/kokoro` | 10,723 | Local text to speech | The default voice for a native companion |

### The name

Roj is the name, the repository's program and the slash command.
Checked on 10 December 2026: no repository of that name in the author's account; one small TypeScript library named `roj` on GitHub; the crate name is free on crates.io; free on Homebrew as formula and cask; taken on npm by a package from 2018 with no description; taken on PyPI by a FreeBSD jail tool that installs a `roj` command, so a machine with both would have two programs of that name.
Trademarks, domain names and app stores were not checked.
Names set aside in an earlier draft: Muster, Quartermaster, Matey, Maren, Tala, Kasama.

### Kun's notes on these choices

| Choice | This design | Kun's notes favour | Difference |
|---|---|---|---|
| Shape | One orchestrator over a command-line program | One orchestrator you talk to, state outside the session, fresh contexts | None |
| Agent interface | Compact command output with a `next:` line; MCP only as a second mode | Agent-first command-line tools over MCP | None |
| Routing | The engine shortlists with reasons; the agent decides; "no skill" is valid | Doubts automatic routers; wants inspectable preferences | Roj shortlists but never decides; preferences are a file |
| Crew | Subagents inside the chat | Persistent sessions over in-chat subagents | At work only in-chat subagents exist; long work goes to Infinitary |
| Manager | Roj has its own engine | Use `npx skills add`, or hand the agent a repository address | Roj keeps pins, edit-safe updates and a Windows file with no Node; `roj try` covers one-off use |
| Language | Rust from nothing | Choose by evidence and task shape; Rust led easy compiled command-line tasks | None; he also names its cost, the compiler's extra fixing loop |
| Tests | Old approved cases become fixtures; real program end to end | Trusts tests a person gave authority, and end-to-end over unit | None in aim; each test names its intent |
| Memory | A plain journal file the user owns | Memory in files you own | None |
| Defaults | One skill per job, pinned, on demand; Roj's own collection whole, followed, on demand | Popular skills should prove their worth before default install | None |
| Running tools | `roj run` starts a registered tool; a script waits for an allow | Agent-first command-line tools the agent runs itself; clear ownership; allow lists | Roj's own skill uses `roj run` for the record and the check; never required |
| Notes | Four files in the root of the memory store | His repository keeps the same four files at its root | None |

His notes do not cover Rust library picks, Windows shells or virtual machines, signing on Windows, Copilot or JetBrains specifics, work against personal memory, or naming.
These are advice, never instruction.

## 15. Scope limits

What Roj does not do, and what it does not promise.
Each limit is a decision.

1. **Roj calls no model.**
   The host's agent does all thinking.
   The voice companion starts a model, so it is a separate program, `roj-voice`, in its own workspace.
2. **Roj is not an MCP client.** `roj mcp` serves four tools (`route`, `load`, `done`, `run`) and, because no MCP tool can record a yes, `run` there refuses any tool or plan step that acts outside the machine; Roj connects to no other MCP server.
3. **Roj installs and updates no program but itself, and itself only when you run `roj upgrade`** ([ADR-0055](adr/0055-roj-upgrades-itself.md)).
   It registers tools and prints an install hint.
   It holds a collection's scripts, pinned, as it holds skills.
4. **Roj is not a sandbox.**
   A script runs with the user's rights, after the user allows that version.
5. **Roj cannot block a program the agent starts itself.**
   The host's permission prompt is the guard; Roj's checks apply to `roj run` only.
6. **Roj cannot hear the user.** `approved` is a record the skill writes; the optional terminal confirmation is the strict setting.
7. **Roj stores no password and types none.**
   The wiki's token is kept by the tool that reads it, and the sign-in of the repository a copy goes to by Git.
8. **Roj installs no hooks and registers skill files only.**
   A skill's own hooks or start rule are not installed.
9. **Roj cannot detect two skills that give opposite instructions.**
   It shows what loads together.
10. **Roj does no hosted service work.**
    No server, no account, no telemetry.
    Sync uses the user's own Git and sign-in.
11. **Roj reads no dotfiles** and no private repository it was not told to register.
12. **Roj in WSL serves only WSL.**
    A Windows-side Roj serves Windows projects.
    They do not share a store.
13. **Roj does not sync `roj.toml`.**
    Sync carries the journal and the user's notes.
14. **The first releases are unsigned.**
    Signing is considered only if the Windows side is needed and refused.
15. **No PowerShell installer.**
    `cargo install roj` is a second way, for a computer with Rust; the pasted line stays the main install.
    A Homebrew tap and a `winget` entry are later public listings and ask first.
16. **No voice in `roj`.**
    The skill answers to its spoken name when a host has dictation; the listener is a separate Mac-only program, `roj-voice`.
17. **Hosts are a first set.**
    A host marked untested is not promised until a test shows it working; piece 23 holds the tests still owed.
18. **No skill authoring tooling beyond the starter pack's `skill-creator`.**
    Roj is not a marketplace.
19. **Roj writes to no wiki and builds no graph of one.**
    It searches a live wiki through a tool the user registered, and a folder of Markdown pages the user keeps through an index on their computer (ADR-0047).
    It copies one Confluence space at a time, text only, when the user runs `roj wiki update`, into a private repository the user made for it (ADR-0049); it creates no repository, copies nothing by itself and leaves out what is restricted, who wrote a page and each page in which `gitleaks` finds a secret.
    It writes no page of the user's own, and finds a page by its words, not its meaning; other words for a problem, and the search line of each page, come from the agent (ADR-0048).
    It cannot tell a name someone typed into a page, or a secret that `gitleaks` does not know.
    When a tool was registered without `--outside` and neither a lookup nor `[tickets]` names it, only the plan's mark makes it wait, so a call is not held when it names no run, or a run with no step for that tool.
    Roj cannot check that the agent names the step `known-fix` or keeps wiki text out of `roj done --note`; the skill tells it to.
20. **Not verified yet:** which folders JetBrains Copilot reads on a paid plan; whether an employer allows MCP (so MCP is never the base path); whether a managed Windows computer runs an unsigned file; fetching one pinned commit through a work proxy with the installed Git (first known at the move in piece 10, since no work computer is used for a test); whether each host follows a link in its skills folder (so Roj copies by default); the Rust parts working together, file size and build time.
21. **The two `roj ticket` commands only read Jira, and the limit is theirs alone** ([ADR-0056](adr/0056-jira-tickets-by-two-reads.md)).
    Under a yes to a step that is not a ticket step, `roj run` can still start jira-cli with any arguments, a comment included.
    The token stays with jira-cli, which Roj knows by its registered name only.
    Rules R16 and R17 are about what Roj itself sends and writes: it cannot stop an agent that starts jira-cli by itself, or that writes a ticket's text into a need, a note or a file; the skill tells it not to.

## 16. Rules to prove

Each rule is one sentence from the [PRD](PRD.md), [VISION.md](../VISION.md) or this document, and the owner approves it by merging it.
`Covers` names the code that could break it.
A change to that code waits for the rule's proof, until a piece in the [build plan](BUILD-PLAN.md) that names the rule is done.
`sh scripts/proofs.sh` runs the proofs.

| Rule | In plain words | Tool | Covers |
|---|---|---|---|
| R1 | A run that was stopped or done never opens again, whatever other command is running. | TLA+ | `crates/roj-core/src/ledger.rs`, `crates/roj-core/src/commands/ledger.rs`, `crates/roj-core/src/commands/check.rs`, `crates/roj-core/src/commands/done.rs`, `crates/roj-core/src/commands/run.rs` |
| R2 | A tool marked as acting outside the computer, or a step the plan marks so, starts only after a yes to the plan as it stands. | TLA+ | `crates/roj-core/src/ledger.rs`, `crates/roj-core/src/tool.rs`, `crates/roj-core/src/lookup.rs`, `crates/roj-core/src/commands/ledger.rs`, `crates/roj-core/src/commands/run.rs`, `crates/roj-core/src/commands/mcp.rs`, `crates/roj-core/src/commands/check.rs`, `crates/roj-core/src/manifest.rs`, `crates/roj-core/src/commands/tool.rs`, `crates/roj-core/src/commands/add.rs` |
| R3 | The text of a page that a search for a known fix found is kept only while that search runs. | TLA+ | `crates/roj-core/src/ledger.rs`, `crates/roj-core/src/lookup.rs`, `crates/roj-core/src/atomic_file.rs`, `crates/roj-core/src/atomic_file/`, `crates/roj-core/src/commands/ledger.rs`, `crates/roj-core/src/commands/run.rs`, `crates/roj-core/src/commands/done.rs`, `crates/roj-core/src/commands/check.rs` |
| R4 | Roj runs a collection's script only at a version you allowed. | TLA+ | `crates/roj-core/src/allow.rs`, `crates/roj-core/src/tool.rs`, `crates/roj-core/src/commands/run.rs`, `crates/roj-core/src/commands/tool.rs`, `crates/roj-core/src/commands/update.rs`, `crates/roj-core/src/commands/update/` |
| R5 | Commands that run at the same time, or are killed part-way, never lose a registered skill or what another command saved. | TLA+ | `crates/roj-core/src/registry.rs`, `crates/roj-core/src/registry_lock.rs`, `crates/roj-core/src/lock.rs`, `crates/roj-core/src/manifest.rs`, `crates/roj-core/src/store.rs`, `crates/roj-core/src/follow.rs`, `crates/roj-core/src/commands/add.rs`, `crates/roj-core/src/commands/add/`, `crates/roj-core/src/commands/update.rs`, `crates/roj-core/src/commands/update/`, `crates/roj-core/src/commands/remove.rs`, `crates/roj-core/src/commands/tool.rs`, `crates/roj-core/src/commands/setup.rs`, `crates/roj-core/src/commands/doctor.rs`, `crates/roj-core/src/atomic_file.rs`, `crates/roj-core/src/atomic_file/`, `crates/roj-core/src/commands/wiki.rs` |
| R6 | An update keeps your edits: it merges them with the new version, or on a conflict writes nothing for that skill. | Lean | `crates/roj-core/src/merge.rs`, `crates/roj-core/src/state.rs`, `crates/roj-core/src/store.rs`, `crates/roj-core/src/commands/update.rs`, `crates/roj-core/src/commands/update/` |
| R7 | Nothing is handed to Infinitary without your yes. | TLA+ | `crates/roj-core/src/infinitary.rs`, `crates/roj-core/src/commands/handoff.rs`, `crates/roj-core/embedded/skills/roj/SKILL.md`, `crates/roj-core/embedded/skills/roj/handoff.md`, `crates/roj-core/embedded/call-roj.md`, `plugins/`, `voice/roj-voice/src/claude.rs`, `voice/roj-voice/src/run.rs`, `crates/roj-core/src/ledger.rs`, `crates/roj-core/src/commands/ledger.rs` |
| R8 | Roj overwrites no file it did not write, and setting up loses nothing you wrote in your own files. | TLA+ | `crates/roj-core/src/atomic_file.rs`, `crates/roj-core/src/atomic_file/`, `crates/roj-core/src/mcp_config.rs`, `crates/roj-core/src/opencode.rs`, `crates/roj-core/src/host.rs`, `crates/roj-core/src/notes.rs`, `crates/roj-core/src/commands/setup.rs`, `crates/roj-core/src/commands/setup/`, `crates/roj-core/src/commands/init.rs`, `crates/roj-core/src/sync.rs` |
| R9 | Syncing keeps every run exactly once, and a forgotten run does not come back. | TLA+ | `crates/roj-core/src/sync.rs`, `crates/roj-core/src/journal.rs`, `crates/roj-core/src/forgotten.rs`, `crates/roj-core/src/notes.rs`, `crates/roj-core/src/commands/forget.rs`, `crates/roj-core/src/commands/sync.rs` |
| R10 | The voice listener never takes a spoken yes for a step that acts outside the computer. | TLA+ | `voice/roj-voice/src/answer.rs`, `voice/roj-voice/src/claude.rs`, `voice/roj-voice/src/run.rs`, `voice/roj-voice/src/turns.rs` |
| R11 | A run is recorded only in the profile that made its plan, and one profile's history never ranks a skill in another. | Lean | `crates/roj-core/src/profile.rs`, `crates/roj-core/src/journal.rs`, `crates/roj-core/src/rank.rs`, `crates/roj-core/src/commands/route.rs`, `crates/roj-core/src/commands/load.rs`, `crates/roj-core/src/commands/done.rs`, `crates/roj-core/src/commands/ledger.rs`, `crates/roj-core/src/commands/run.rs`, `crates/roj-core/src/ledger.rs`, `crates/roj-core/src/commands/handoff.rs`, `crates/roj-core/src/sync.rs` |
| R12 | No title, link or text of a wiki page reaches the journal, a shared store or the project. | Lean | `crates/roj-core/src/journal.rs`, `crates/roj-core/src/wiki.rs`, `crates/roj-core/src/commands/route.rs`, `crates/roj-core/src/commands/load.rs`, `crates/roj-core/src/commands/done.rs`, `crates/roj-core/src/commands/run.rs`, `crates/roj-core/src/commands/ledger.rs`, `crates/roj-core/src/sync.rs` |
| R13 | A page with a read restriction, its own or from a page above, is never copied from a Confluence space, and neither is a page in which a secret is found. | Lean | `crates/roj-core/src/wiki_copy.rs`, `crates/roj-core/src/wiki_copy/`, `crates/roj-core/src/secrets.rs` |
| R14 | Every skill is in exactly one state, and every state has a way out. | Lean | `crates/roj-core/src/state.rs`, `crates/roj-core/src/skill.rs`, `crates/roj-core/src/store.rs` |
| R15 | Removing a skill keeps your edited copy for undo and never removes a line of the journal. | Lean | `crates/roj-core/src/store.rs`, `crates/roj-core/src/journal.rs`, `crates/roj-core/src/commands/remove.rs` |
| R16 | A `roj ticket` command sends Jira nothing but one of its two reads: one ticket by its key, or your tickets in the open sprints. | Lean | `crates/roj-core/src/tickets.rs`, `crates/roj-core/src/commands/ticket.rs`, `crates/roj-core/src/commands/run.rs`, `crates/roj-core/src/commands/check.rs`, `crates/roj-core/src/commands/ledger.rs`, `crates/roj-core/src/process.rs`, `crates/roj/src/commands/ticket.rs` |
| R17 | No title, link or text of a ticket reaches the journal, a shared store or the project. | Lean | `crates/roj-core/src/tickets.rs`, `crates/roj-core/src/tickets/`, `crates/roj-core/src/commands/ticket.rs`, `crates/roj-core/src/commands/run.rs`, `crates/roj-core/src/commands/ledger.rs`, `crates/roj-core/src/commands/route.rs`, `crates/roj-core/src/process.rs` |

Where each rule comes from: R1 PLN-3, flows 2; R2 TUL-2, TUL-4, TUL-5; R3 RTE-5; R4 TUL-3, TUL-6; R5 ADR-0037; R6 REG-4; R7 INF-1; R8 VISION 7, ADV-2, ADV-4, the RojSetup model; R9 MEM-4, chapter 8; R10 chapter 12; R11 MEM-2, chapter 8; R12 RTE-6; R13 RTE-8; R14 REG-12; R15 REG-5; R16 TUL-7; R17 TUL-7.
