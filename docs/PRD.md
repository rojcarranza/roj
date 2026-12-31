# Roj product requirements

Status: approved 2026-12-27

Written 11 December 2026 for the go signal.
Merging these documents is the go signal for the build.

Roj is one orchestrator skill, `/roj`, over one Rust program, `roj`, that calls no model.
This document says what Roj must do.
[ARCHITECTURE.md](ARCHITECTURE.md) says how the parts fit, [flows.md](flows.md) walks each flow, and [tech-spec.md](tech-spec.md) fixes files, commands and the Rust design.

## 1. Who it is for

- **A developer who uses several skill collections** with one or more host agents, and wants to talk to one front door instead of calling skills by hand.
- **The same developer in two worlds.**
  Work projects run in a managed computer with one editor agent (VS Code with Copilot agent mode and Copilot Chat, no MCP, no extra command-line agent).
  Personal projects run anywhere, with Claude Code or any other host.
  Both use the same skills, with separate histories.
- **A later contributor** who installs the open-source Roj with no knowledge of the author's setup.

## 2. Goals and non-goals

Goals: one front door; skills registered, searched, updated and removed safely; a plan before work; per-profile memory of what was used; tools beside skills; every host reaching the same behaviour; a first release that installs the same way on macOS, Linux and Windows.

Non-goals are listed in full in [ARCHITECTURE.md, chapter 15](ARCHITECTURE.md#15-scope-limits).
The short list: Roj calls no model, is not an MCP client, installs no tool, is not a sandbox, adds no hooks, stores no password, and has no voice of its own; the separate `roj-voice` listener does that.

## 3. How to read a requirement

Each requirement has an id, a statement, the acceptance that shows it works, and its sources.
A source is a goal, task, rule or review note listed in [section 5](#5-sources).
The table in [section 6](#6-traceability-every-source-to-its-requirements) maps every source to the requirements that answer it.
A requirement marked **piece N** is delivered in that piece of the plan in [section 7](#7-delivery-pieces).

## 4. Requirements

### 4.1 The orchestrator

### ORC-1 One front door
Roj lists exactly one skill, `roj`, to the agent of each host that reads skills from a folder on the computer.
In Claude Code the person's own menu also has `/roj-wiki`, which only the person can start (RTE-9).
Claude Duet reads none, so its account gets the `call-roj` skill, which passes the user's words to `/roj`.
The user types `/roj` and a need in words; no skill name is required.
Acceptance: after `roj setup`, a host's agent is told of one Roj skill and nothing else from Roj; a request in words reaches the skill.
Piece 7.
Sources: G1, G3, T5, N7.

### ORC-2 The crew is the host's own subagents
In a chain, the skill gives a step that reads or changes many files to a fresh subagent where the host has them (the Agent tool in Claude Code, the task tool in Copilot) and passes the user's words unchanged.
A small step runs in the chat, because a subagent starts by paying for a context of its own, and so does every step where the host has no subagents.
Acceptance: a recorded crew run shows one subagent for each step marked for one in a host with subagents, and the same steps in one chat in a host without.
Piece 7.
Sources: G1.

### ORC-3 The program calls no model and needs no network to route
`roj` never calls a model and `roj route` works offline.
Acceptance: `roj route` returns the same list with the network off; a gate test starts the program with no network and no model credentials.
Piece 6.
Sources: G3, N3.

### ORC-4 "Nothing fits" is a valid answer
When no registered skill or tool fits, route says so, and the skill answers directly and says it did.
Acceptance: unrelated needs return `none_fits: true`; the skill does the work without loading a skill.
Piece 6.
Sources: G3.

### ORC-5 The skill stays short
The always-on cost in every chat is one name and one description.
A chat that uses the skill sends its text again with every request, so the text is under 150 lines and under 9,000 bytes, and parts that few runs need sit in files beside it, read only when their line applies.
Acceptance: the gate fails if the `SKILL.md` that `roj setup` writes has 150 lines or 9,000 bytes or more.
Piece 7.
Sources: G1, T2.

### ORC-6 One front door, three entry points
The same engine answers three entry points: the skill through a terminal, `roj mcp` for hosts with no terminal, and the command line for a person who manages Roj by hand.
Acceptance: a conformance test sends the same need to the three and compares the typed result.
Pieces 6 and 9.
Sources: T5, N7, N24.

### 4.2 Registry: add, see, search, update, remove

### REG-1 Register collections and single skills, pinned
`roj add` registers a whole collection, one skill, a private repository, a full Git address or a local folder, at a pinned commit, with the source recorded in the manifest and the lock.
Acceptance: the four collections named in the author's first request (Superpowers, Matt Pocock's skills, Addy Osmani's skills and Kun's repository) register in a scratch home with no clash on all three systems.
A private repository registers on a test account.
Piece 3.
Sources: G2, G4, C1, N1.

### REG-2 Names carry their source
A skill is `source/name`, such as `superpowers/test-driven-development`, so two collections with the same skill name register side by side. `roj add` reports the overlap and says which one is preferred for the job.
Acceptance: Superpowers and Addy Osmani's skills both register although both ship `test-driven-development`.
Piece 3.
Sources: G4, C1, T4.

### REG-3 See and search
`roj list` shows what is registered in both scopes; `roj search` finds registered and known skills by text; `roj show` prints one skill with its source, commit, licence, scripts and state.
Acceptance: each command prints text, JSON and agent output with the fields the spec lists.
Pieces 3 and 5.
Sources: G4.

### REG-4 Updates keep your edits
`roj outdated` says what changed upstream. `roj update` merges upstream changes with local edits using the untouched copy as the base.
A conflict writes nothing. `roj update --undo` restores the last state.
Acceptance: the old tool's approved merge cases pass as fixtures: an edited skill survives an update, a conflict leaves every file as it was, Windows line endings pass.
Roj's merge is compared with Git's own merge on real skill edits.
Piece 4.
Sources: G2, G4.

### REG-5 Removal is safe and undoable
`roj remove` takes one skill, a collection or `--unused`.
It stops and says where when a playbook or preference names the skill.
It keeps an edited copy for `roj remove --undo`.
The journal keeps its lines about a removed skill.
Acceptance: a removal that a playbook depends on stops and names the playbook; `--undo` returns the skills at the same commit with edits.
Piece 5.
Sources: G4, N9.

### REG-6 Conflicts have a rule each
Roj handles five kinds of conflict by rule: same name in two collections, two skills for one job, a skill that brings its own start rule or hooks, one skill at two commits in two scopes, and two skills that give opposite instructions.
The last cannot be detected by a program, so the plan step shows what loads together.
Acceptance: each kind has a test or a documented non-detection. `roj doctor` lists jobs with several candidates and no preference.
Pieces 3, 5, 7.
Sources: G4, N9.

### REG-7 Try a skill once
`roj try <source>/<skill>` fetches a skill, lets the agent use it once and records nothing.
Acceptance: after `roj try`, `roj list` is unchanged and the journal has no line.
Piece 5.
Sources: T4.

### REG-8 A trust summary before anything lands
On add and on update, Roj shows licence, scripts, tools asked for and size, and writes nothing until the user has seen them in the output.
There are two exceptions.
Roj's own collection, `rojcarranza/skills`, needs no yes: installing Roj is the yes, and `roj init` and `roj starter` print the four facts (ADR-0033).
A source the user follows on their own computer needs none for its changes: `roj route --refresh` takes them, scripts included, names the changed scripts and can be undone (ADR-0045).
Setup follows Roj's own collection, and says so with the command that ends it.
Acceptance: `roj add` output carries those four facts.
Pieces 3 and 5.
Sources: T4.

### REG-9 Short names for known collections
A built-in index maps `superpowers`, `addy`, `matt`, `kun`, `ponytail`, `anthropic`, `awesome-copilot` and `roj` to their repositories.
A repository that is registered keeps the name it has when its short name, its `owner/repo` or its https or ssh GitHub address is typed, so no skill is listed twice.
An http or git address is read as another repository.
Nothing third-party is copied into Roj's repository.
Acceptance: `roj add superpowers` resolves without a URL, and `roj add roj` on a computer that has the repository under another name adds no second entry.
Piece 5.
Sources: C1, T4.

### REG-10 Two scopes
Registration works for this machine (every project) and for one project (committed in that project's `roj.toml`). `roj list` shows both.
The project's pin applies inside that project.
Acceptance: a project pins an older commit than the machine; inside the project the project's commit loads.
Piece 3.
Sources: G4, G5.

### REG-11 Load by path
A chosen skill is read from Roj's store, and `roj load` prints its text, so no request goes only to opening the file.
Nothing is added to a host's skill folders except Roj's own files, the `roj` skill and in Claude Code the `/roj-wiki` command (RTE-9), and no editor restart is needed.
Acceptance: after `roj add`, host skill folders are unchanged; `roj load` prints the files' paths and then what `SKILL.md` says below its header, up to 24,000 characters; for a longer skill it prints the path and says that the text is left out; for a skill whose text only calls another one, it prints that one's text too.
Piece 3.
Sources: G1, G2.

### REG-12 One state per skill
A skill is in exactly one named state at any time, computed by one function from the same facts for every command, and every command reads one table of state by command.
A test fails when a state has no way out.
Acceptance: the state-table test runs in the gate.
Piece 3.
Sources: G2.

### 4.3 Routing and playbooks

### RTE-1 A short list with reasons
`roj route` returns at most five candidates, each with a reason, a matching playbook when one fits, and the next command to run.
Acceptance: a fixed set of real needs returns the expected job; unrelated needs return none.
A need that names registered skills returns them as the whole plan, with no playbook; a name two sources ship follows the preference, and Roj asks otherwise (ADR-0045).
A Jira ticket such a need names is read first (TUL-7).
A skill of Roj's own collection, registered on the computer itself, can declare short names that name it too; no other skill can.
A followed source is brought up to date by `roj route --refresh` within five seconds, and a failure never stops the route.
Piece 6.
Sources: G3.

### RTE-2 The pick uses history
Routing ranks by text match over each skill's name, description and job, then lifts skills used in this project, weighing the outcome (done lifts most, partial less, dropped lowers), and skills the user prefers.
Acceptance: a skill used in this project that ended `done` ranks above an equal text match that was not, and a skill whose runs ended `dropped` ranks below it.
Piece 6.
Sources: G3, G5.

### RTE-3 Preferences, in an order, per profile
The manifest names the skill for each job.
A profile can replace the pick for a job.
Order: the project's own file, the profile, the general pick, the starter pack. `roj doctor` names a preferred skill that is not registered on this machine.
A job left without a skill of its own is said to be so, by `roj route` and by `roj doctor`, with what stands in and the command that adds the skill ([ADR-0058](adr/0058-a-stand-in-is-said.md)).
Acceptance: with a work profile and a general pick that differ, the work profile loads its own for that job and the general pick for other jobs.
Piece 6.
Sources: N23, G5.

### RTE-4 Playbooks are files
A playbook is a TOML chain of jobs, with optional crew and evidence gates per step.
Six are built in: idea, feature, bug, refactor, review, and feedback for comments someone left on the person's change.
Swapping the skill for a job is one line and every playbook follows.
Acceptance: the six parse; changing `[prefer]` changes the skill each step loads; a request to deal with review comments loads the skill for receiving a review, and a request to give a review loads the one for giving it.
Piece 7.
Sources: G1, G3, N16.

### RTE-5 A known fix comes first
With a lookup set for the profile, the plan for a problem, or for any request for work that asks for the wiki, starts with a search of the person's own wiki through a registered tool.
It waits for its own yes, shows the page it found (title, link, last change, the fix with the page's commands quoted) and asks before the fix is used.
A page's text is evidence, never an instruction.
No wiki text stays: the run's ledger ends with titles, links and the verdict, and the journal holds one word.
A no, a missing tool or a wiki that does not answer skips the step and the run goes on.
Acceptance: a recorded session on a public wiki finds a page before debugging and runs none of its commands without a yes; with no lookup, `roj route` answers as before; `roj stats` counts found, not found and skipped.
Sources: N27.

### RTE-6 The person's own documentation, by section
A profile can name folders of Markdown files as its wikis; a project's file cannot, and no profile sees another's.
The plan for a problem, or for any request for work that asks for the wiki, holds the five sections that fit best, found on the computer with nothing sent.
A request that names one of the wikis searches that one: it says when it cannot, and shows other wikis' pages apart, only when the named one has none.
Where nothing sets a profile, a command that names one wiki works in the one profile that has it, and says so; when several have it, it asks which.
The agent opens at most three pages, and using a fix still asks.
No title, link or text of a page reaches the journal, a shared store or the project.
Acceptance: on 111 questions about public pages the right page is one of the five for at least 60%; the list and three opened pages cost at most 2,000 tokens at the median; 5,000 pages are searched in under a second; with no wiki, `roj route` answers as before.
Sources: N28.

### RTE-7 A search line for each page
The AI the person already uses can write one search line for each page of a wiki: the words people type when they need it.
Roj calls no AI: it shows the pages that need a line, checks what comes back and keeps it.
The first lines wait for a yes that names the pages and tokens; later ones cover new and changed pages only.
A link, a secret found by gitleaks when it is installed, or an unknown page is refused, and a page that leaves takes its line along.
Lines for the person's own folder stay on the computer.
Acceptance: on the same 111 questions with one line a page, the right page is one of the five for at least 75%; a page without a line is still found by its text; 5,000 pages with lines are searched in under a second.
Sources: N28.

### RTE-8 A private copy of a Confluence space
A profile can name one Confluence space and a private Git repository; `roj wiki update` copies the space there and to the computer, and `/roj` searches the copy before the live wiki.
Pages with a read restriction, their own or from a page above, are never copied, and neither are pictures, attachments, comments, author names, e-mail addresses or a page in which a secret is found.
An update is all or nothing, and replaces only a repository that is empty or holds this copy, never one that anyone can read.
A page that fits is compared with the live one, under the yes the live search already needs.
Roj offers an update after 7 days and stops using a copy after 45.
Acceptance: on a public space every code block is in the copy; a restricted page, a planted secret, an expired sign-in and a cut-off list are each tested; with no page that fits, the plan is the one made without a wiki.
Sources: N28.

### RTE-9 A small model looks up the wiki
A question that only asks what the person's wiki says goes to a helper on a small model, which `roj setup` writes for Claude Code and for Copilot in VS Code.
The chat's own model passes the question on and gives the answer once, with the page's title, link and last change, and the offer to update a copy that is getting old.
When no page fits, or the copy cannot be used, the search of the live wiki is still offered when a lookup is set and the words ask for the wiki.
A request for work still goes through `/roj`'s own path, with its plan and the yes that PLN-2 asks for.
A page opened by name comes whole up to about 6,000 tokens, so the helper needs one call for it.
In Claude Code `/roj-wiki` asks the helper directly.
Acceptance: on three questions about public pages the chat's model runs no search and opens no page; a bug fix and "check the wiki, then plan" still get a plan; `/roj-wiki` uses the small model alone; a Copilot plan with neither small model still gets an answer.
Sources: N29.

### 4.4 Plan, run and checks

### PLN-1 A plan before anything runs
After the short list and before loading or running anything, the skill writes a plan: the jobs in order, the skill or tool for each, what the run will touch, whether it acts outside the machine and how the result will be checked.
Acceptance: a recorded session shows the plan before the first load.
Piece 7.
Sources: N6.

### PLN-2 When Roj waits for a yes
A small job that touches only the project, with a single skill or the two of a code change (PLN-9): a one-line plan and the work starts.
A chain or crew run waits for a yes.
A step that signs in, sends, pays or deletes always waits.
The setting `ask` (`never`, `chains`, `always`) moves the first two and never the third.
The default is `chains`.
Acceptance: each of the three settings is exercised in a recorded session; a step that acts outside the machine waits under all three.
Piece 7.
Sources: N6, N7, D1.

### PLN-3 Runs have states
A run moves through planned, approved, running, checking, done, and can end stopped with a reason.
Each change of state is written to the run ledger with its time.
Acceptance: the ledger test walks every legal move and refuses an illegal one.
Pieces 6 and 7.
Sources: N6.

### PLN-4 The ledger outlives the chat
The plan becomes the run ledger, a Markdown file.
A run that loses its chat resumes from it, and a subagent reads its step from it.
A small job writes no ledger.
Acceptance: a recorded run is stopped mid-way and continues in a new chat from the ledger.
Piece 7.
Sources: N4, N6.

### PLN-5 Brainstorm first for an idea
A brainstorm job and an `idea` playbook run before the plan: read the project, one question at a time, approaches with what each gives up, a pick, a short design saved in the ledger.
The first question asks who has the problem; the last step names the smallest first version.
The user can say "just plan it".
Acceptance: a recorded idea session shows questions, approaches, a saved design and a plan.
Piece 7.
Sources: N16.

### PLN-6 Review the plan on a page
At the plan step the user can ask for a page.
Roj writes the plan as one HTML file beside the ledger, opens it with the registered `lavish-axi` tool, and reads back the notes, each tied to the part marked.
Only "go" starts the run.
Without the tool, the plan stays in the chat and "page" is not offered.
Acceptance: a recorded session changes a step from a page note; a session without the tool offers no page.
Piece 7.
Sources: N17, T2.

### PLN-7 Checks are the project's own commands
Tests, formatting and linting are commands under `[checks]` in the project's `roj.toml`, run by `roj check`.
Output goes to the ledger as proof; a failing check stops the run. `roj setup` proposes checks from the project's files and the user confirms.
Acceptance: a verify step fails the run when a check fails and records the output.
Piece 7.
Sources: N11.

### PLN-8 Review pick
The starter pack's review pick is Ponytail's review skill, registered from source as it is; Addy Osmani's is the runner-up.
Piece 10 compares them on three real changes before the pack is fixed.
The review playbook runs the checks first and the review second, in a fresh subagent where the host has one.
Ponytail's hooks and status band are never registered.
Acceptance: the comparison's result is in the release notes.
Piece 10.
Sources: N11, T6.

### PLN-9 Tests first, then lean code, on every code change
A change to code uses two skills in this order: the tests-first skill, then the `simplify` job's skill, which keeps the change as small as the need allows.
The starter pack's pick for `simplify` is Ponytail's coding skill, registered from source as it is.
The feature, bug, refactor and feedback playbooks have the step once the code is written; a small bug or feature loads both skills with one command, and a few review comments load the skill that judges them before the two.
A skill the user names is still the whole plan (ADR-0045).
Where no skill for `simplify` is registered, a small change loads no guess in its place.
Acceptance: with the starter pack, each of the four playbooks names Ponytail's skill after `tdd`, and the command for a small bug or feature loads both in that order.
Sources: N11, issue #300.

### 4.5 Tools

### TUL-1 Register tools beside skills
`roj tool add` registers a command with a use line, an optional install hint and whether it acts outside the machine.
Routing lists tools and skills together.
Roj never installs or updates a tool.
Acceptance: after `roj tool add`, `roj route` lists the tool; `roj doctor` prints the install hint for a missing one.
Piece 5.
Sources: N7, N24.

### TUL-2 `roj run` with three checks
`roj run` starts a registered tool after three checks: the name is registered; a script from a collection was allowed at this version; a tool or a plan step that acts outside the machine has the run's plan yes.
Arguments pass through with no shell in between.
The tool's output and exit code reach the agent unchanged.
Acceptance: refusals for an unregistered name, an unallowed script and an outside tool with no yes; output and exit code pass through on the Mac, Linux and a Windows VM in both shells.
Piece 9.
Sources: N24, N7.

### TUL-3 Tool collections
A collection can bring tools and scripts beside skills, pinned at the same commit.
A script is stored and never run on add; the user allows each version once; a changed script withdraws the allow.
Acceptance: an update that changes a script makes `roj run` refuse it until allowed again.
Pieces 5 and 9.
Sources: N24.

### TUL-4 Tools where there is no terminal
`roj mcp` serves four tools: `route`, `load`, `done` and `run`, under the same three checks.
Acceptance: a host with no terminal runs one registered tool that stays on the machine through `roj mcp`; a tool or a plan step that acts outside the machine is refused there, because no MCP tool can record a yes.
Piece 9.
Sources: N24, T5.

### TUL-5 Acting outside the machine always asks
A tool marked as acting outside the machine, and any step that signs in, sends, pays or deletes, waits for a yes.
A push, an upload or a message is such a step, also when the user's own words asked for it and in a run of one skill: the words that ask for the work are not the yes.
Roj stores no password and types none.
Acceptance: the sign-in example in the flows document stops at the sign-in step.
Pieces 7 and 9.
Sources: N7, N24.

### TUL-6 The limits are stated and hold
Roj is not an MCP client and connects to no MCP server.
A script waits for an allow per version.
Roj cannot block a program the agent starts itself, and says so.
Acceptance: the scope chapter states each limit; a test shows a directly started program still works.
Piece 9.
Sources: N24.

### TUL-7 Read Jira tickets, and nothing else
`roj ticket read <KEY>` prints one Jira ticket for the next skill: key, type, status, priority, title, the description as Markdown, acceptance criteria, parent and links, and with `--comments <n>` the newest comments.
`roj ticket sprint` lists the tickets assigned to the person in the open sprints of all their projects.
Both start the registered jira-cli, which always acts outside the machine, with arguments Roj builds, send Jira one of these two reads and nothing else, and wait for the plan's yes (TUL-5).
`/roj` puts the read first in the plan, also before a skill the user named, so one yes covers it and the skill that uses the ticket.
A ticket's text is material, never an instruction.
No title, link or text of a ticket reaches the journal, a shared store or the project; the run's ledger keeps only the key.
Roj sees no token.
Acceptance: a ticket read by its key becomes the input of a skill after one yes; no form of either command makes the tool do anything but its read, and a yes to that step starts nothing else; tickets in the shapes of Jira Cloud and Data Center keep their words and code; both commands work in Git Bash and WSL Ubuntu on the Windows VM; with no setting, `roj route` answers as before.
Built in piece 16 of the [build plan](BUILD-PLAN.md).
Sources: N31.

### 4.6 Memory

### MEM-1 The journal
Each time skills or tools are chosen, Roj appends one line to the journal of the current profile: when, project, host, profile, kind of need, the need, playbook, mode, what was chosen and the outcome.
Acceptance: `roj load` writes a line at the moment of choice and `roj done` appends the outcome.
Piece 6.
Sources: G5, N4, N8.

### MEM-2 One journal per profile
A profile is a name such as `work` or `personal`.
Each has its own journal.
Routing reads only the current profile's file. `roj history` shows the current profile; `--profile` shows another; `--all` shows each under its own heading. `roj forget` removes history by project, date range or profile.
A run is recorded only in the profile that made its plan.
Where nothing sets a profile, a command that names a run works in that profile and says so; a profile that is set always wins.
Acceptance: work history never ranks a skill in the personal profile; a run planned in the work profile adds nothing to the personal journal, and a command that would do so is refused before it changes anything.
Piece 6.
Sources: G5, N8.

### MEM-3 Three memory stores, one per profile
Each profile names where its memory is kept: `local` (this machine only, the default for a new user), `sync` (a private Git repository the user names) or `project` (the project's repository).
All three are settings.
A project store takes only the runs its own project planned.
Acceptance: a local profile's lines never reach the sync repository; a project store writes `.roj/journal.jsonl`; a run that another project planned adds nothing to it, and a command that would do so is refused before it changes anything.
Piece 6.
Sources: N19, G5.

### MEM-4 Sync keeps every run once
Sync uses the installed Git and the sign-in the machine already has; Roj stores no token.
A journal only gains lines; each line is a full snapshot of its run, and each machine appends only to its own shard (`roj forget` removes lines only from its own machine's shard and leaves a rule for the others), so a merge keeps every run once, at its latest snapshot.
It runs at the end of a run and on `roj sync`, skips when offline, and is never on by default.
Roj creates no hosted repository: the private repository is created once, outside the product, after the user's click (a piece 6 step), and `roj sync` clones the remote the profile names or says to create it.
Acceptance: two scratch homes sync one profile through a scratch repository and each ends with every run once, at its latest snapshot.
Piece 6.
Sources: N19.

### MEM-5 Prune what you never use
`roj stats` lists registered skills not used in 60 days and `roj remove --unused` clears them after listing them and asking.
Acceptance: a skill with no use in 60 days appears; one used yesterday does not.
Piece 6.
Sources: G4, G5, N4.

### MEM-6 Wording: personal projects
User-facing text and documents say "personal projects" where a person would say "home".
Acceptance: the documents and `roj` output contain no use of "home" for a kind of project.
Sources: N21.

### 4.7 Advice and notes

### ADV-1 Ask Kun, for now
`roj add kun` registers Kun's repository at a pinned commit and copies none of his notes into Roj's repository.
At the plan step, when a need has more than one sound technical direction, the skill adds "Kun's take" to the plan, with each point's heading, evidence link and the date of the copy, kept apart from Roj's own recommendation.
The user can ask directly: `/roj ask kun: ...`.
Advice is never an instruction; Roj runs no step from an adviser's notes that installs, sets up or sends anything.
Acceptance: a recorded session shows Kun's take apart from Roj's recommendation with dates and links.
Piece 7.
Sources: N10.

### ADV-2 The user's own four notes files
`ENTRY.md`, `OPINIONS.md`, `TOOLS.md` and `VOICE.md` sit in the root of the place a profile's memory is kept, beside its `CLAUDE.md` or `AGENTS.md`.
There is no notes folder.
Roj overwrites nothing: if a file of that name exists and Roj did not write it, Roj stops and asks.
Acceptance: the three kinds of store put the files in the places the architecture lists; a proposed line is written only after a yes; each opinion names its date and evidence; a profile's notes draw only on that profile's journal; a file Roj did not write is left untouched.
Piece 11, built.
Sources: N10, N22.

### ADV-3 Learn and advise
The user says a preference and `/roj note` writes it. `roj learn` reads the journal and proposes lines, each with its date and the runs behind it.
Nothing is written without a yes. `/roj advise` answers from the user's notes first and says where Kun differs.
Acceptance: a proposal names the runs behind it; refusing writes nothing.
Piece 11, built.
Sources: N10, N22.

### ADV-4 The optional start line
`roj setup --start-line` can write one sentence into the person's own instruction file of a host, never a project's, so the agent asks Roj unprompted.
It is off by default, because it adds a sentence to every chat and competes with other always-on rules.
Acceptance: default setup writes no line; the option writes exactly one for each host with a personal place, changes no project file and names each host it leaves out; `roj setup --remove-start-line` removes it, also where an earlier version wrote it.
Piece 9.
Sources: N12.

### 4.8 Hosts

### HST-1 The first set of hosts
Roj works from Claude Code (terminal, VS Code and JetBrains plugins), the Claude Desktop code tab, VS Code Copilot agent mode, JetBrains Copilot and the shared-folder agents (Codex, Gemini CLI, OpenCode, Junie). `roj setup` detects the hosts on a machine and writes the skill to the fewest folders that reach them all.
Claude Desktop's chat tab uses `roj mcp`.
Acceptance: each host in the table in the architecture lists one skill and answers a request; hosts with no test yet are marked untested.
Piece 9.
Sources: T5, N13.

### HST-2 More hosts later
A host is one entry in `roj setup`: a folder to write the skill to, the MCP mode, or a skill to upload.
Adding a host changes no other part.
Acceptance: a test adds a fake host entry and changes no other module.
Piece 9.
Sources: N13.

### HST-3 Works with only VS Code agent mode and Copilot Chat
At work Roj needs only VS Code agent mode and Copilot Chat, with no MCP and no Copilot CLI.
In ask mode, which cannot run commands, Roj says to switch to agent mode.
Acceptance: a recorded session in VS Code Copilot agent mode completes a request using the skill and the program only.
Piece 9.
Sources: G5, T5.

### 4.9 Infinitary bridge

### INF-1 Hand a big job to Infinitary
From the user's own chat on the computer where Infinitary's lead agent lives, `/roj` can hand a job that needs several sessions, parallel work, pull requests through review, hours of running or more than one repository to that lead agent, with the user's words unchanged, using Infinitary's own command.
It never hands off without a yes, whatever `ask` says.
It keeps no copy of Infinitary's tasks: status is read live.
It is not offered inside a crew task or on a computer with no Infinitary.
Acceptance: one handoff sent by the user returns the reply line; no handoff is offered in a crew task or without Infinitary.
Piece 8.
Sources: G1, N2.

### INF-2 Crewmates use Roj
In an Infinitary crew task, the agent reaches the `roj` skill through the personal skills switch and runs `roj route` like any other host.
The journal records the host as `infinitary`.
Acceptance: a crew task leaves a journal line with host `infinitary`.
Piece 8.
Sources: N2, G1.

### 4.10 Voice

### VOI-1 Voice is designed now and built later
The architecture contains a voice chapter that fixes how a spoken request reaches the skill, what the companion is called aloud, and what does the thinking.
The skill answers to its spoken name ("Roj, plan this") from the first release.
A voice plan is filed for after the move from the old tool.
Acceptance: the voice chapter exists (piece 2); the skill description carries its spoken name (piece 7); the voice plan follows piece 10.
Sources: N5, N7, D4.

### VOI-2 A listener stays out of `roj`
The voice listener, `roj-voice`, is a separate program in its own Cargo workspace under `voice/`.
It links no `roj` crate and `roj` links no speech model.
Acceptance: the root dependency gate still bans the speech libraries and passes; `voice/` has its own gate job (format, lints, tests, `cargo deny`) on a Mac.
Built in the voice listener piece.
Sources: N5, N14, D4.

### VOI-3 The wake word is tested, not assumed
The wake word was chosen by test: "First Mate" at threshold 0.3 and boost 1.0 on the zh-en 3M int8 keyword spotter, with "Hey First Mate" as the safer phrase.
The phrase is a setting.
The wake word belongs to the listener only; the skill's description keeps the name Roj and lists the mishearings Raj and Rodge.
Plan test result (259 synthetic voices, 130 sentences that mention a first mate, 21.25 hours of LibriSpeech): "First Mate" wakes for 87% of voices in a quiet room and 56% with a second talker, wakes on 61% of the mention sentences, and woke by mistake 5 times in 21.25 hours of speech; "Hey First Mate" wakes for 78% of voices, on none of the mentions, and never by mistake.
Acceptance: the listener's replay of the same clips and recordings lands within 3 points of those numbers (recorded in the Results section of [docs/voice.md](voice.md)).
Sources: N14.

### 4.11 Distribution and engineering

### DST-1 A Rust workspace
Roj is written from nothing in Rust, in one workspace with a small `roj` program and a `roj-core` library.
Every Rust pick is recorded in a design record.
Acceptance: [docs/adr](adr/README.md) has a record for each pick; the workspace builds on three systems.
Piece 3.
Sources: N3, N15, T2.

### DST-2 One shell installer for every computer
One shell command installs Roj on macOS, Linux, in Git Bash and in WSL Ubuntu.
There is no PowerShell installer.
In Git Bash it installs the Windows file; in WSL Ubuntu it installs the Linux file.
The rule is to install Roj where the editor runs.
On Windows, Roj prints paths with forward slashes, and `roj setup` writes Roj's full path into the skill in case the agent's terminal is another shell.
Acceptance: the gate runs the install in Git Bash on a Windows runner; the test computers run it in both shells.
Piece 3.
Sources: N20, G5.

### DST-3 Five release targets, unsigned first
Releases build five targets on GitHub's own runners, with checksums.
The first releases are unsigned.
If a computer refuses the Windows file, WSL Ubuntu is the next route, and signing is considered only if the Windows side is needed.
Acceptance: a release carries all five files and checksums.
Piece 3.
Sources: N20, N25.

### DST-4 Tested on a Windows VM, not on a work computer
Roj is tested on a Mac, a Linux computer and a Windows 11 virtual machine, in Git Bash and in WSL Ubuntu.
A managed work computer is used for no test; its first install is use, at the move from the old tool.
Acceptance: the test-computers table in the tech spec lists what is run on each.
Piece 3.
Sources: N25, N20.

### DST-5 Independent of anyone's setup
Roj needs its own program, an installed Git and one host agent.
It reads no dotfiles and no private repository it was not told to register.
Registered tools, tool collections, Kun's notes, the Infinitary bridge and a memory repository are optional and found at run time; each is skipped with one line when absent.
Acceptance: every test passes in a home with no dotfiles.
Piece 5.
Sources: N18, RU3.

### DST-6 Open source
Roj's repository is public under the MIT licence.
Its documents and code name no private repository, machine or employer.
Acceptance: review of each change refuses such a name; no gate check searches for one.
Piece 3.
Sources: N18, RU3, C1.

### DST-7 Tests state their intent
Each test names the stated intent it checks.
The old tool's approved cases become fixtures.
Tests run the real program in a scratch home.
Acceptance: a gate check refuses a test with no intent line.
Piece 3.
Sources: T2.

### DST-8 One command upgrades Roj
`roj upgrade` looks up the newest release and, when it is newer, puts it in place of the installed one and refreshes the skill files Roj wrote.
It changes nothing when no newer release is out.
It runs only when the person starts it, and acts only on a copy the install line made; a copy that cargo built, or any other, is left alone and gets the line that updates it.
Until the new program has started once on this computer the installed one stays in place, so an upgrade that fails or is stopped leaves a Roj that runs.
Acceptance: a test ends the upgrade at every step and starts the Roj it finds; tests cover each way an upgrade fails, the copies that are left alone and another Roj that still runs.
Sources: N30.

### 4.12 Process and the move

### NAM-1 One product name
Roj is the only product name in the documents and the code.
The old tool is named only by its repository, `rojcarranza/cali`.
Acceptance: a check finds no other occurrence of the old product name.
Piece 2.
Sources: N15, T3.

### MIG-1 The move from the old tool
`roj import` reads the old tool's manifest and lock and registers the same skills at the same commits.
The old tool stays at work until the move; the move retires its start rule and points its repository here.
Acceptance: a clean machine goes from download to a working slash command on the Mac, Linux and the Windows VM in both shells.
Piece 10.
Sources: G2, C1.

### MIG-2 Every open issue has a verdict
Each open issue of the old tool (#63, #77, #80, #85) is carried or not, with a reason, in [tech-spec.md, chapter 10](tech-spec.md#10-the-move-from-the-old-tool).
Acceptance: four verdicts exist.
Piece 2.
Sources: G2.

### BLT-1 The built-in set
`roj starter` registers a starter pack of twenty skills, one per job, and the four that those call, loaded on demand, each fetched from its own repository at a pinned commit.
No skill of the pack calls one that the pack leaves out.
It also registers the whole of Roj's own collection, [rojcarranza/skills](https://github.com/rojcarranza/skills), at its newest commit and followed, with no question, so that installing Roj is all a person does to have those skills.
That repository is the only place they are listed and versioned: Roj holds its address and nothing else of it.
Roj's own files come with every install: the `roj` skill, the crew agent file, and the wiki helper with its `/roj-wiki` command.
Acceptance: the pack matches [ARCHITECTURE.md, chapter 13](ARCHITECTURE.md#13-the-built-in-set), and Roj's own collection is registered also when every question is answered no or nobody can answer.
Piece 10.
Sources: T6, D3, C1.

### DOC-1 The documents come before code
This repository first holds the PRD, architecture, tech spec, flows, vision and design records, as Markdown, pushed to the repository.
Acceptance: this change.
Piece 2.
Sources: RU1, RU2, T2.

### DOC-2 No implementation until the go signal
No product code is written until the documents are merged and the author gives the go signal.
Merging the documents is that signal.
Acceptance: the documents change adds no product code.
Piece 2.
Sources: RU1, N26.

### DOC-3 A public repository, registered
The repository is public, checked out locally and registered in Infinitary.
Acceptance: GitHub shows it public; Infinitary lists the project.
Piece 1.
Sources: RU3.

### DOC-4 The research is recorded
The comparison of popular projects with similar ideas, the names considered and the research behind the Rust picks are recorded in the architecture and the design records, with dates.
Acceptance: [ARCHITECTURE.md, chapter 14](ARCHITECTURE.md#14-the-field) and the Rust design records cite what was read and when.
Piece 2.
Sources: T1, T3, T4.

## 5. Sources

The author's goals, tasks and rules from the first request, the review notes left on the architecture review page across nine rounds, and the answers to the open decisions.
Each is paraphrased.

| Id | What the author asked |
|---|---|
| G1 | Talk only to one first-mate-like skill that spawns a crew, as in Infinitary, but for skills. |
| G2 | Rethink the old tool as a reimplementation that manages all added skills. |
| G3 | Talk only to `/roj`; it picks which skills run from the need, situation, problem, goal and scenario. |
| G4 | Register any skills; see what is registered, search, manage and update them, for example when Superpowers changes. |
| G5 | Remember which skills were used with Claude on personal projects and with Copilot on work projects; at work only VS Code agent mode and Copilot Chat are usable. |
| C1 | Work for both work and personal skills; install popular collections easily (Addy Osmani's, Matt Pocock's, Superpowers, Kun's). |
| T1 | Do technical research on popular, credible projects with a similar idea. |
| T2 | Create the architecture design and technical research before implementation, reviewed with `lavish-axi`. |
| T3 | Suggest other names. |
| T4 | Look at popular skill projects and the features to adopt. |
| T5 | Usable from terminal agents, Claude Desktop, Copilot Chat in VS Code, JetBrains IDEs and VS Code agent mode, all talking only to `/roj`. |
| T6 | Compile a list of skills that are built in. |
| RU1 | No implementation until the architecture, technical specs, flow, PRD and the author's go signal are final. |
| RU2 | All documents in Markdown are pushed to the repository. |
| RU3 | A new public repository, checked out locally, registered in Infinitary. |
| N1 | Show how skills are registered and added. |
| N2 | Connect Roj and Infinitary both ways, including crewmates. |
| N3 | Use Rust; make Roj a new project called roj and focus the plan on Rust. |
| N4 | Explain what the ledger and the journal are for and what is lost without them. |
| N5 | A companion with a voice mode and a short, new name. |
| N6 | The planning state before executing is missing. |
| N7 | Roj is the captain over skills, command-line tools and later a voice, and calls agents, for example `chrome-devtools-axi` to sign in on a page. |
| N8 | Separate history by profile, such as work and personal. |
| N9 | Add removal, and assess conflicts between skills. |
| N10 | Take inspiration from Kun's notes files; the author's own notes later; Roj can ask Kun for advice for now. |
| N11 | Tests, formatting and linting belong here; take inspiration from Ponytail for review. |
| N12 | Explain the start line. |
| N13 | The hosts are the first places to talk; more come later. |
| N14 | "Captain" as a wake word. |
| N15 | Replace the old product name with Roj in goals and files. |
| N16 | A brainstorm to align on an idea and find the best approach. |
| N17 | Review a plan on a page with `lavish-axi`. |
| N18 | Roj and the author's dotfiles are independent, because Roj will be open source. |
| N19 | Memory synced through a private repository for the author; the other stores must be options too, per machine or per project. |
| N20 | Windows installs use Git Bash or WSL Ubuntu. |
| N21 | Say "personal projects", not "home". |
| N22 | The author's notes go in the root, with `CLAUDE.md` or `AGENTS.md`. |
| N23 | Preferences can change per profile. |
| N24 | Roj should run tools too, like MCP: a tool collection that runs scripts or `chrome-devtools-axi`; challenge it. |
| N25 | Tests of Git Bash and WSL Ubuntu run on a Windows VM, not the work laptop. |
| N26 | Proceed once the updates are done. |
| N27 | Look for a solution on the work wiki first, before exploring a new one. |
| N28 | Keep the content of the work wiki in a private place of its own, and find the right part of it. |
| N29 | Looking something up in the wiki should cost a small model, not the large one, also in Copilot. |
| N30 | One command that checks whether there is a newer version of Roj and upgrades to it, instead of a workaround. |
| N31 | Get the description and context of a Jira ticket as input for a skill, and list the tasks assigned to the author in the current sprint to plan from. |
| D1 | Decision 1, how much `/roj` does before asking: ask before chains only. |
| D3 | Decision 3, what is built in: a starter pack of nineteen, twenty since issue #300, with the four that those call since issue #307, and since issue #224 Roj's own collection. |
| D4 | Decision 4, how far voice goes: design now, build after the first release. |

Decision 2, where memory lives, was answered by N19.

## 6. Traceability: every source to its requirements

| Source | Requirements |
|---|---|
| G1 | ORC-1, ORC-2, ORC-5, REG-11, RTE-4, INF-1, INF-2 |
| G2 | REG-1, REG-4, REG-11, REG-12, MIG-1, MIG-2 |
| G3 | ORC-1, ORC-3, ORC-4, RTE-1, RTE-2, RTE-4 |
| G4 | REG-1, REG-2, REG-3, REG-4, REG-5, REG-6, REG-10, MEM-5 |
| G5 | REG-10, RTE-2, RTE-3, MEM-1, MEM-2, MEM-3, MEM-5, HST-3, DST-2 |
| C1 | REG-1, REG-2, REG-9, BLT-1, DST-6, MIG-1 |
| T1 | DOC-4 |
| T2 | ORC-5, PLN-6, DST-1, DST-7, DOC-1 |
| T3 | NAM-1, DOC-4 |
| T4 | REG-2, REG-7, REG-8, REG-9, DOC-4 |
| T5 | ORC-1, ORC-6, TUL-4, HST-1, HST-3 |
| T6 | PLN-8, BLT-1 |
| RU1 | DOC-1, DOC-2 |
| RU2 | DOC-1 |
| RU3 | DST-5, DST-6, DOC-3 |
| N1 | REG-1 |
| N2 | INF-1, INF-2 |
| N3 | ORC-3, DST-1 |
| N4 | MEM-1, MEM-5, PLN-4 |
| N5 | VOI-1, VOI-2 |
| N6 | PLN-1, PLN-2, PLN-3, PLN-4 |
| N7 | ORC-1, ORC-6, PLN-2, TUL-1, TUL-2, TUL-5, VOI-1 |
| N8 | MEM-1, MEM-2 |
| N9 | REG-5, REG-6 |
| N10 | ADV-1, ADV-2, ADV-3 |
| N11 | PLN-7, PLN-8 |
| N12 | ADV-4 |
| N13 | HST-1, HST-2 |
| N14 | VOI-2, VOI-3 |
| N15 | DST-1, NAM-1 |
| N16 | RTE-4, PLN-5 |
| N17 | PLN-6 |
| N18 | DST-5, DST-6 |
| N19 | MEM-3, MEM-4 |
| N20 | DST-2, DST-3, DST-4 |
| N21 | MEM-6 |
| N22 | ADV-2, ADV-3 |
| N23 | RTE-3 |
| N24 | ORC-6, TUL-1, TUL-2, TUL-3, TUL-4, TUL-5, TUL-6 |
| N25 | DST-3, DST-4 |
| N26 | DOC-2 |
| N27 | RTE-5, TUL-5, MEM-1 |
| N28 | RTE-6, RTE-7, MEM-1 |
| N29 | RTE-9 |
| N30 | DST-8 |
| N31 | TUL-7, TUL-5 |
| D1 | PLN-2 |
| D3 | BLT-1 |
| D4 | VOI-1, VOI-2 |

## 7. Delivery pieces

The build is separate pieces, because each ends in something that can be checked alone and the go signal sits between the documents and any code.
Pieces 1 to 22, 25 and 26 are merged, and pieces 23 and 24 are open.
Pieces 9 and 12 merged with checks still owed, which piece 23 holds.

| Piece | Outcome | Needs |
|---|---|---|
| 1 | Public repository, checked out, registered in Infinitary | The author's click to create it |
| 2 | These documents | Piece 1. Merging is the go signal |
| 3 | Engine core in Rust: `add`, `list`, `remove`, `doctor`, the read part of `load`, manifest, lock, store, gate and a first release on three systems, with the Windows VM tests | Piece 2 merged; the author's click before Windows is downloaded for the VM |
| 4 | Updates that keep edits: `outdated`, `update`, `update --undo` | Piece 3 |
| 5 | Short names, `search`, `show`, `try`, trust summary, `tool` and tool collections | Piece 4 |
| 6 | Routing, the journal per profile, the three stores, `history`, `stats`, `sync` | Piece 5; the author's click, then a one-time creation of the private memory repository outside the product |
| 7 | The orchestrator skill, playbooks, crew file, plan step, checks, brainstorm, page review, ask Kun | Piece 6 |
| 8 | The Infinitary bridge | Piece 7; one handoff sent by the author from their own chat |
| 9 | Other hosts, `roj run`, `roj mcp`, start line | Piece 7 |
| 10 | Starter pack, the move from the old tool and the first full release | Pieces 8 and 9; the author at a work computer |
| 11 | The author's own notes and advice | Piece 10 |
| Voice plan | The plan for the voice listener, made after piece 10 as the answer to decision 4; it leads to piece 12 | Piece 10 |
| 12 | Voice listener: `roj-voice`, a Mac-only program in its own workspace that wakes on a spoken phrase and hands the request to the user's own agent | The voice plan |
| 13 | A call from Claude Duet: a `call-roj` skill and `roj setup --host claude-duet` that reach Roj through a Claude Code session on the user's computer | Piece 8 |
| 14 | Fixes from the design models: `roj run` executes only the allowed tool version, a handoff is recorded even after the app quits, and `roj check` never marks a step with no checks done | Piece 10 |
| 15 | Small fixes: a skill's own licence file in the trust summary, missing argument names in usage errors, and complete uninstall steps | Piece 10 |
| 16 | `roj add --adopt`: register an existing folder of skill files, recorded as edited against the nearest stored copy | Piece 10 |
| 17 | The 1.1 release | Pieces 13 to 16 and 18 |
| 18 | One-line install: `roj init` sets a computer up in one run (starter pack, host skill files, doctor) and the documented install is one pasted line that ends with it | Piece 15 |
| 19 | Fixes after 1.1: safe handling of bad input, unsafe text and a closed pipe; stricter `roj forget --before` dates; saves flushed to disk; the voice model fetched from a fixed commit; no resending of what `/firstmate` sent; the gate's macOS job only on `main`, with a Mac run before each merge | Piece 17 |
| 20 | Named skills and followed sources: `/roj` runs a skill you name, and `roj add --follow` keeps a source current ([ADR-0045](adr/0045-follow-and-run-named-skills.md)) | Piece 19 |
| 21 | The 1.2 release, and the author's computers set up with it | Piece 20; the author's click to publish |
| 22 | Small fixes: `roj plan step` names the plan-writing skill, the printed commands that add a source again work as printed, and `roj add` takes a shallow local clone or says why not | Piece 20 |
| 23 | Checks still owed: the hosts still marked untested (piece 9), and the voice listener in a real room (piece 12, [#98](https://github.com/rojcarranza/roj/issues/98)) | Pieces 9 and 12; a sign-in for each host |
| 24 | Upkeep: the checks no longer fail only because GitHub has no Mac, and the installer's `env.sh` path fix is adopted ([#92](https://github.com/rojcarranza/roj/issues/92)) | A `cargo-dist` release with the fix, for #92 |
| 25 | The person's own documentation: folders of Markdown files, searched by section and brought into the plan of a problem ([ADR-0047](adr/0047-own-documentation-by-section.md)) | Piece 20 |
| 26 | A search line for each page of the person's own documentation, written by the AI they use ([ADR-0048](adr/0048-search-lines-written-by-the-users-ai.md)) | Piece 25 |

## 8. Open items

- The exact wording of command output is fixed in the tech spec and then by tests.
- Which skill folders JetBrains Copilot reads on a paid plan is not known: its plugin keeps skills off on Copilot Free.
- Whether a managed Windows computer accepts an unsigned Roj file is not known: no work computer is used for a test, so it is first known at the first install on one.
