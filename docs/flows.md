# Roj flows

Written 11 December 2026 for the go signal.
Output shown is a sample to show the shape; projects and counts are invented.
[tech-spec.md](tech-spec.md) fixes exact keys and wording.

Contents: [1 the request](#1-the-request-flow-nine-steps) - [2 run states](#2-run-states) - [3 brainstorm](#3-an-idea-brainstorm-first) - [4 review a plan on a page](#4-review-a-plan-on-a-page) - [5 a tool that acts outside](#5-a-tool-that-acts-outside-the-machine) - [6 add](#6-register-a-skill-or-collection) - [7 update](#7-update-and-undo) - [8 remove](#8-remove) - [9 memory](#9-memory-the-journal-profiles-and-sync) - [10 setup and install](#10-install-and-setup) - [11 Infinitary](#11-infinitary-both-ways) - [12 advice](#12-advice-and-notes) - [13 the move](#13-the-move-from-the-old-tool) - [14 voice](#14-a-spoken-request) - [15 a known fix](#15-a-known-fix-first) - [16 your own documentation](#16-your-own-documentation)

## 1. The request flow: nine steps

A normal request costs three short engine calls and shows a plan before anything runs.
The skill's text stays under 150 lines and 9,000 bytes.

![Flow of the nine-step request.](diagrams/request-flow.svg)

| Step | Who | What happens | Fails how |
|---|---|---|---|
| 1 | You | State the need in words, after `/roj` | Host has no `/roj`: run `roj doctor`; ask mode: Roj says to switch to agent mode |
| 2 | Skill | Restates the need in one line; classifies it as idea, feature, bug, refactor, review, feedback, research, docs or other (`act` for a need that drives a tool) | An ambiguous need: the skill asks one question |
| 3 | Engine | `roj route --refresh` updates followed sources, then returns the skills the need names as the whole plan, or at most five candidates with reasons, a playbook if one fits, `none_fits`, and `next:`; a Jira ticket the need names is read before either ([flow 17](#17-a-jira-ticket-as-the-input)) | Engine missing: the skill says Roj is not installed and answers without it |
| 4 | Skill | Picks the smallest path that does the job well and writes the plan; for a playbook the plan becomes the ledger with every step `planned` | n/a |
| 5 | You | Say go, change a step, ask for a page, or stop. Not asked for a small job that stays in the project, unless `ask = "always"` | A "stop" moves the run to `stopped` |
| 6 | Engine | `roj load` prints the chosen skill's path and text and writes one journal line | Skill not registered: refused with the registered neighbours; nothing written |
| 7 | Skill and subagents | Run the steps in the chat; a step across many files goes to a subagent. Each subagent reads its step and the user's words from the ledger and reads its skill first, then reports what it followed | A subagent ignores its skill: the crew file tells it to report what it followed |
| 8 | Engine | `roj check` runs `[checks]`, saves output as proof | A check fails: the run stops with the output; nothing is claimed done |
| 9 | Engine, skill | `roj done` records the outcome (`done`, `partial` or `dropped`); the skill reports with evidence | n/a |

**Sample plan, step 4.**

```text
Roj: This is a bug. Plan:
  1 debug     superpowers/systematic-debugging
  2 tdd       superpowers/test-driven-development
  3 simplify  ponytail/ponytail
  4 verify    checks: test
  touches: src/auth, tests/auth      acts outside this machine: no
Go, change a step, or stop?
```

A step that goes to a subagent has the word `subagent` beside it.

**When Roj waits for the yes.**
A small job, at most two source files of the project, with one skill or, for a code change, tests first and then the `simplify` skill: the plan is one line and Roj goes on; the project's checks still run.
A chain or crew run: Roj waits.
A step that signs in, sends, pays or deletes: Roj always waits. A push, an upload or a message is such a step, also when your own words asked for it.
A handoff to Infinitary: Roj always waits. `ask = "never"` moves the first two to "start"; `ask = "always"` moves the small job to "wait".
The third and fourth never move.

**Sample engine answer, step 3.**

```text
$ roj route --kind bug "login test fails only on CI" --agent
kind: bug  project: acme/web  host: copilot-vscode  profile: work
playbook: bug (4 steps)
  1 debug     superpowers/systematic-debugging       used here 3x
  2 tdd       superpowers/test-driven-development    used here 5x
  3 simplify  ponytail/ponytail
  4 verify    superpowers/verification-before-completion
also[2]:
  matt/diagnosing-bugs   text match 0.61, never used here
  own/ci-triage          text match 0.58, used here 1x
none_fits: false
next: small job in this project (at most two source files and their tests, nothing sent outside): go on without asking, roj load superpowers/test-driven-development ponytail/ponytail --kind bug --mode direct; larger: plan the playbook
```

**A request that needs no skill.**

```text
You:  /roj rename this variable to userId
Roj:  No skill fits a one-line rename, so I am doing it directly.
```

## 2. Run states

A run has these states: `planned`, `approved`, `running`, `checking`, `done`, and can end `stopped` with a reason.

| From | To | Trigger | Written by |
|---|---|---|---|
| (new) | planned | The plan is saved as a ledger | `roj ledger new` |
| planned | approved | The user's yes, or the setting that needs none | `roj ledger approve` |
| planned | stopped | The user stops | `roj ledger state --to stopped --reason` |
| approved | running | The first step starts | `roj ledger state` |
| approved | stopped | The user stops before any step starts | `roj ledger state`, `roj done` |
| running | checking | All steps report done | `roj ledger state` |
| running | stopped | A step fails and the user stops, or the user stops | `roj ledger state` |
| checking | done | Every check passes | `roj ledger state` |
| checking | running | A step is added after the checks pass, such as an optional step, and has its own yes | `roj ledger state` |
| checking | stopped | A check fails (`roj check` stops the run) or the user stops | `roj ledger state` |

Any other move is refused with the legal moves listed.
Each step has its own state (`planned`, `running`, `done`, `failed`, `skipped`) and a proof field.
A run that loses its chat resumes from the ledger: the skill runs `roj ledger show` and continues at the first step not `done`.

## 3. An idea: brainstorm first

When the need is an idea with no clear approach, or the user types `/roj brainstorm: ...`, the `idea` playbook runs two jobs before the plan: `brainstorm`, then `plan`.
Nothing is loaded for the run and nothing runs, until the yes at step 5.

```text
You:  /roj brainstorm: a weekly digest of what the team shipped
Roj:  This is an idea, so I brainstorm before I plan.
      Who reads the digest, and what do they do today without it?
You:  the four of us; today we scroll the merged pull requests
Roj:  Three approaches:
        1 a script in CI that posts merged titles   smallest; no summaries
        2 an agent job that writes a summary        reads well; costs tokens weekly
        3 a page that groups changes by area        most to build and keep
      I would start with 1 and add 2 if titles are not enough.
You:  1
Roj:  Design saved in the ledger. Plan now, or see the design on a page?
```

1. The skill reads the project first.
2. It asks one question at a time.
   The first asks who has the problem and what they do today.
3. It lays out approaches and what each gives up; the user picks.
4. It writes a short design that ends by naming the smallest first version, saved in the ledger.
5. The plan step reads the design.

The user can answer "just plan it" at any point, which skips the rest.
A brainstorm changes no code and runs no tool that acts outside the machine.
The skill is `brainstorm` in `[prefer]`, Superpowers' `brainstorming` by default; a profile can name another.

## 4. Review a plan on a page

```text
Roj:  Plan ready: 4 steps. Go, change a step, page, or stop?
You:  page
Roj:  Plan opened with lavish-axi. Leave notes on any part.
      ... you mark step 2: "reuse the existing CI job" ...
Roj:  I read 1 note and changed step 2 to reuse that job.
      Go, change a step, page, or stop?
You:  go
```

1. The user answers `page`. `page` is offered only when `[plan] review` names a registered tool that `roj doctor` finds.
2. `roj ledger page` renders the plan and design as one HTML file beside the ledger.
3. The skill opens it with `roj run lavish-axi open <file>` and waits for the tool to return the user's notes.
4. The skill changes the plan in the ledger, redraws the page and asks again.
5. Only "go" starts the run.

Without the tool, nothing breaks: the plan stays in the chat.
Roj uses the tool's local review; publishing a page outside the machine is a step that asks first.

## 5. A tool that acts outside the machine

```text
You:  /roj sign in to the staging admin page and check the banner text
Roj:  This needs a browser. Plan:
        1 open the page with chrome-devtools-axi
        2 sign in with the browser's saved sign-in, or stop for you to type
        3 read the banner and report it with a screenshot
      Step 2 signs in, so I ask first. Go?
You:  go
```

1. `roj route` returns `tools[1]: chrome-devtools-axi ... asks first` and `skills: none fits`.
2. The plan marks step 2 as acting outside the machine.
   The setting cannot move this: Roj waits.
3. After "go", the skill approves the ledger (`roj ledger approve --step 2`), then runs each command through `roj run`.
   `roj run` checks the plan's mark too, so step 2 waits even when its tool was registered without `--outside`.
   A project's check that starts a marked tool makes its step wait the same way, and `roj check` refuses it until then.
   It looks again right before the start, so a plan you change or stop at the last moment starts nothing.
4. Roj stores no password and types none: the sign-in uses the browser's saved sign-in, or the step stops for the user to type.

**Each `roj run` call.**

```text
$ roj run chrome-devtools-axi open https://example.com
refused: acts outside this machine, and the plan has no yes
next: show the plan and wait for a yes
```

```text
$ roj add own/team-tools
registered 2 skills, 3 tools
scripts: 2, not allowed yet
$ roj run pr-checks 412
refused: script pr-checks is new at 9f2c1ab
next: roj show pr-checks, then roj tool allow pr-checks --version <the version roj show prints>
$ roj tool allow pr-checks --version sha256:4c2e...
allowed pr-checks at 9f2c1ab
```

![Flow of a tool that acts outside the machine, from the checks to the run.](diagrams/tool-run.svg)

## 6. Register a skill or collection

![Flow of registering a skill or collection.](diagrams/register.svg)

```text
$ roj add superpowers
registered 15 skills from obra/superpowers at 22f0b46
licence MIT  scripts 2 none loaded until asked for
$ roj add addy
registered 26 skills from addyosmani/agent-skills
note: 1 name also exists in superpowers
  addy/test-driven-development
  superpowers/test-driven-development preferred for job tdd
```

1. Resolve: a short name from the built-in index, an `owner/repo`, a full Git address, a local folder, or `source/skill` for one skill.
2. Fetch one pinned commit with the installed `git`, using the machine's own sign-in, proxy and certificates.
   Git checks every fetched file against the pinned commit.
3. Show the trust summary and write nothing until it is printed.
4. Write the manifest line (what was asked), the lock line (commit and content hash) and the store (files, plus an untouched copy of each).
5. Report overlaps.
   A name that exists in another collection registers anyway, because names carry their source.
   When no `[prefer]` line names the job, Roj asks on a terminal which skill to prefer and writes the pick; elsewhere it prints `next: roj add --prefer <job>=<skill>`, and `roj doctor` lists the job until a line exists.

Scope: `roj add` registers on this machine; `roj add --project` writes the project's own `roj.toml`.
Add from a chat in words ("add the superpowers skills") runs the same command and shows the trust summary first.

**Try once.** `roj try matt/grill-me` fetches into a folder under the data folder's `try/`, prints the path to read, and records nothing; the folder goes 24 hours later.

## 7. Update and undo

```text
$ roj outdated
outdated[1]:
  superpowers  behind: 3  changed: 4  edited-by-you: 1
next: roj update superpowers
```

![Flow of an update.](diagrams/update-and-undo.svg)

1. Before changing anything Roj saves the current state for `roj update --undo`.
2. Unedited skills take the upstream copy; edited skills merge three ways with Git's own merge, keeping the line endings of the user's copy.
3. A conflict writes nothing for that skill and names the file; the others still update, the run exits `4`, and `roj update --strict` makes any conflict stop the whole update.
   `roj update <source>/<skill> --resolve mine` or `--resolve theirs` merges that skill again, keeping one side's lines where both changed the same lines.
4. A changed script needs a yes before the update writes it; the update lists each skill with the files upstream changed, shows a changed tool script's lines, and a script that was allowed loses its allow, so `roj run` refuses it until `roj tool allow`.
   A followed source is the exception: `roj route --refresh` writes its new and changed scripts with no yes ([ADR 0045](adr/0045-follow-and-run-named-skills.md)); a script that was allowed still loses its allow.
5. `roj update --undo` restores the lock, the store and the allow state as they were: the update's undo record keeps the allows of the tools it changed, so an allow given to the new script meanwhile goes and the old one comes back.

## 8. Remove

![Flow of removing a skill.](diagrams/remove.svg)

- `roj remove --unused` lists skills with no use in 60 days, asks, then removes the ones the user confirms.
- `roj remove --undo` restores the last removal at the same commit with the user's edits.
- A skill a `[prefer]` line or a playbook names is not removed: Roj names the file and the line, and `--force` removes it anyway.
- With `--force`, routing offers the next candidate for the job the skill filled.

## 9. Memory: the journal, profiles and sync

**One line.**

```json
{"id":"01JF...","seq":3,"t":"2026-12-10T09:14:02+01:00","project":"acme/web","host":"copilot-vscode","profile":"work","kind":"bug","need":"login test fails only on CI","playbook":"bug","mode":"playbook","skills":["superpowers/systematic-debugging","superpowers/test-driven-development"],"outcome":"done"}
```

`roj load` writes the line with `outcome: "started"` at the moment of choice.
Each later `roj load --run`, tool use and `roj done` appends a new line with the same run id and the next `seq`, each a full snapshot of the run so far.
Readers keep the highest `seq` per run id.

**Read it back.**

```text
$ roj history --project .
profile work  acme/web  14 runs  copilot-vscode 12, claude-code 2
  superpowers/test-driven-development  5
  superpowers/systematic-debugging     3
$ roj history --all
profile work      3 projects  41 runs
profile personal  5 projects  63 runs
$ roj stats --unused
9 registered skills never used in 60 days   next: roj remove --unused
```

**Sync.**

![Flow of the journal, profiles and sync.](diagrams/memory-and-sync.svg)

- Sync is per profile and never on by default.
  A `local` profile never reaches the repository.
- It runs at the end of a run and on `roj sync`, and is skipped offline.
- Roj creates no hosted repository.
  The first time, `roj sync` clones the remote the profile names, or says to create the private repository first.

## 10. Install and setup

**Install, any computer.**

![Flow of install and setup.](diagrams/install.svg)

1. Paste the one line in the shell where the editor runs: Git Bash for VS Code on Windows, WSL Ubuntu for projects opened inside WSL.
2. The installer detects the system, downloads the release file, checks its checksum and adds `~/.local/bin` to that shell's start-up files.
   The line's own `export PATH="$HOME/.local/bin:$PATH"` puts Roj on the path of the shell it runs in, and its last part, `roj init`, runs the setup below.
3. Both shells can have Roj at once; each is its own Roj with its own skills and journal.
4. On Windows, Roj prints paths with forward slashes, so a path survives a Git Bash command line.

**Setup, in one run: `roj init`.**

1. `roj init` runs `roj setup` for the hosts found, then the starter pack, then `roj doctor`.
2. On a terminal it shows the trust summaries of `superpowers`, `anthropic` and `kun` and asks once; with `--yes` it asks nothing, and with no terminal every answer is no.
   Roj's own collection registers without a question and is followed; its licence, scripts and size print first.
3. A collection that cannot be fetched is left out with its reason, the rest of the run goes on, and the exit code is 1.
4. A host file Roj did not write is kept, named as the problem, and the rest of the run goes on.
5. It prints one summary that ends with what only the person can do: the Claude Duet steps, named once and pointing at docs/usage.md, a sync sign-in, and the way out of anything left.
6. Running it again changes nothing that is right; after an update it refreshes the skill, crew and wiki helper files Roj wrote.

**Setup, step by step: `roj setup`.**

1. `roj setup` detects the hosts on the machine.
2. It writes the `roj` skill to the fewest folders that reach them all, also where a variable moved an app's folder, with Roj's full path inside the skill in case the agent's terminal is another shell.
3. It writes the crew agent file where the host supports one.
4. It asks the profile name (`--profile work`), and proposes `[checks]` for the project from its files; the user confirms.
5. With `--start-line` it writes one sentence into your own instruction file for each host, never a project's; off by default.
6. `roj doctor` reports hosts found, folders written, tools missing with their install hint, jobs with several candidates and no preference, jobs with no skill of their own, preferred skills not registered on this machine and the memory store's state.

## 11. Infinitary, both ways

**Handoff, from the user's own chat on the computer where Infinitary's first mate lives.**

```text
You:   /roj move the three services to the new logger and open one pull request each
Roj:   This is three parallel changes with reviews, which is more than one chat should hold.
       I can hand it to your first mate in Infinitary with your words unchanged, for the project web. Send it?
You:   yes
Roj:   Sent. Your first mate replied: "Starting three tasks, one per service."
       One card is open in Infinitary. Ask me for its status and I will read the cards and tasks from here.
```

0. The skill runs `roj handoff check`; if it says `offered: false` the handoff is not mentioned, unless the user asked for the first mate by name, who then gets the check's reason and nothing more.
1. The skill sees a job that needs several sessions, parallel work, pull requests through review, hours of running or more than one repository or computer, or the user says "ask the first mate".
2. It asks for a yes, always.
3. It runs `roj handoff begin`, which writes a `started` journal line, then `infinitary-axi say` with the user's words unchanged and prints the reply line (`--wait`), reading the skill that `infinitary-axi setup` wrote; Roj adds no copy.
   If `say` fails, it reads `infinitary-axi card list` before sending again.
4. Status is read live with `infinitary-axi card list` and `infinitary-axi task list`; nothing is copied.
5. `roj handoff record --run` ends that line (host and mode `handoff`); it works after the app has quit.

The handoff is not offered inside a crew task, on a computer with no `infinitary-axi`, or where Infinitary's local door is not open, such as a work computer or a first mate's computer with the app closed: the command works only through that door.

**Handoff, from Claude Duet.**
It needs the `call-roj` skill on the user's Claude account (the `roj` marketplace, added once on claude.ai) and a Code session named `roj` in Claude Desktop on the computer where the first mate lives.

```text
You:   Call Roj: add a dark mode to the docs site and open a pull request.
Duet:  asks before it messages your session roj, unless you chose to always allow it
Roj:   One handoff to your first mate, words unchanged. It acts outside this machine. Go, change a step, or stop?
You:   go
Duet:  Your first mate replied: "Filed as a new task. Its plan card waits for you."
```

1. Duet finds the user's own session named `roj`, never a cloud session; with none, it says how to open one and stops.
2. It sends one message, `/roj ask the first mate: <the user's words, unchanged>`, and adds nothing read from mail, pages or files.
3. The session's `/roj` runs the handoff steps above; Duet shows each answer word for word.
4. Duet sends back the user's own answer to the plan and nothing else.
5. Duet reports the reply line as Roj printed it, or Roj's reason when the handoff is not offered, and stops.

**A crew task uses Roj.**

1. The crewmate's agent lists the `roj` skill from `~/.agents/skills` or `~/.claude/skills` (the personal skills switch).
2. It runs `roj route` and `roj load` like any other host.
3. The journal line has host `infinitary`, whatever host name the agent passes: a shell that carries `INFINITARY_AXI_KEY` is a crew task's.

## 12. Advice and notes

**Ask Kun, now.**

1. The need has more than one sound technical direction, or the user types `/roj ask kun: ...`.
2. The skill reads the registered `kun/kun` copy and picks the points that bear on the need.
3. The plan gains a "Kun's take" block: each point with its heading in his `OPINIONS.md`, its evidence link and the date of the copy.
4. Roj's own recommendation follows, separate, and says where it differs.
5. Nothing from his notes is run.

**Your own notes (piece 11).**

1. The user says `/roj note: one small pull request per change`; the skill runs `roj note` with `--yes`, since typing the line is the yes.
2. `roj note` writes the preference as a line in `OPINIONS.md` in the root of the profile's memory place, with the date and `evidence: your words`.
   If a file of that name exists and Roj did not write it, Roj stops before writing anything.
3. `/roj learn` runs `roj learn`, which proposes lines from this profile's journal with the runs behind each; the user names the ones to keep, and only then the skill runs `roj learn --accept <ids> --yes`.
4. `/roj advise <question>` runs `roj advise`, answers from the user's own lines first and names each file and line, then adds Kun's take and says where it differs.

## 13. The move from the old tool

1. Install Roj with the one shell command.
2. `roj import --from-old` reads the old tool's manifest and lock and registers the same skills at the same commits; unknown fields are reported, never dropped.
3. `roj setup` writes the `roj` skill; the old tool's skill and any competing start rule are named, and the user confirms their removal.
4. `roj doctor` shows a clean state.
5. The old repository's readme points to Roj; nothing is archived before the user says so.

## 14. A spoken request

Works from the first release in any host with dictation; a listener of its own is built later.

![Sequence of a spoken request.](diagrams/spoken-request.svg)

With the listener (`roj-voice`, [docs/voice.md](voice.md)): wake word, speech to text, the user's own Claude Code given the words, `/roj` runs as in flow 1 for a single skill (a run that changes the project, or a playbook run, needs a terminal, because `roj check` and `roj ledger` need a typed yes), a short spoken summary at the end.
Typing stays better for precise code and commands.

## 15. A known fix first

With a lookup set ([usage](usage.md#your-wiki-searched-first)), a problem starts with a search of the person's wiki ([ADR-0046](adr/0046-a-known-fix-first.md)).

```mermaid
flowchart TD
    need["You bring a problem, or work that asks for the wiki"] --> route["roj route puts known-fix first"]
    route --> ask{"The plan's question names the search: go?"}
    ask -- "go without the search" --> skipped["Step skipped, with the reason"]
    ask -- "go" --> yes["Two yeses recorded: the plan's and the step's"]
    yes --> search["At most 3 short searches and 3 page reads, through roj run"]
    search -- "no answer, or no tool" --> skipped
    search -- "nothing fits" --> miss["Not found: the searches tried"]
    search -- "a page fits" --> found["Title, link, last change, the fix with its commands quoted"]
    found --> choice{"Use this fix, look further, or ignore it?"}
    choice -- "look further" --> search
    choice -- "use" --> revise["The plan changes to apply the fix and is shown again"]
    choice -- "ignore" --> debug["Debug, tests and checks, as without a lookup"]
    miss --> debug
    skipped --> debug
    revise --> apply["After a yes: apply the fix, then the checks"]
```

**The plan, with Apache's public wiki.**

```text
Roj: This is a bug. Plan:
  1 known-fix  confluence, space MAVEN                asks first
  2 debug      superpowers/systematic-debugging
  3 tdd        superpowers/test-driven-development
  4 simplify   ponytail/ponytail
  5 verify     checks: test
Go? Step 1 searches Confluence (space MAVEN) for "Java heap space".
You can also say go without the search, change a step, page, or stop.
```

What stays afterwards: the ledger's step holds `lookup: hit`, the title, the link and your choice; the journal line gains `"lookup":"hit"`; `roj stats` adds one to its count.
The search is then over for this run: its tool does not start again for that step, and its word does not change.

## 16. Your own documentation

With a folder of Markdown pages set ([usage](usage.md#your-own-documentation)), a problem is looked up there first, on the computer itself ([ADR-0047](adr/0047-own-documentation-by-section.md)).

```mermaid
flowchart TD
    need["You bring a problem, or work that asks for the wiki"] --> words["The agent adds up to 3 lines of search words"]
    words --> route["roj route searches the folder, or the wiki you name, and lists 5 sections"]
    route --> open["The agent opens at most 3 pages with roj wiki read"]
    open -- "a page of a copied space fits" --> live["Step 1, after a yes: open that one page on the wiki"]
    live -- "same version, or it still fits" --> found
    live -- "gone, or it no longer fits" --> plan
    open -- "a page fits" --> found["Title, link, last change, the fix with its commands quoted"]
    open -- "none fits" --> plan["The plan as without a wiki"]
    found --> choice{"Use this fix, look further, or ignore it?"}
    choice -- "look further" --> open
    choice -- "ignore" --> plan
    choice -- "use" --> apply["A plan that applies the fix, shown with its commands; it waits for a yes"]
```

**What the agent sees.**

```text
wiki: notes  pages: 136  found: 5
  notes:ops/login.md#3  changed 2026-12-14
    Login > Password reset
    The login answers 401 until the session cache is cleared.
```

**A question for the wiki.**
A request that only asks what the wiki says takes a shorter way, on a small model ([ADR-0051](adr/0051-a-small-model-looks-up-the-wiki.md)):

```mermaid
flowchart TD
    ask["You ask what your wiki says"] --> work{"Do you also ask for work?"}
    work -- "yes" --> plan["roj route and a plan, as above"]
    work -- "no" --> has{"Does the app have the roj-wiki agent?"}
    has -- "yes" --> helper["The helper searches once and opens the page whole, on a small model"]
    has -- "no" --> chat["The chat does the same: one search, one whole page"]
    direct["/roj-wiki in Claude Code"] --> same["The same helper"]
    same --> end1["Its answer, also when no page fits"]
    helper --> fits{"Does a page fit?"}
    chat --> fits
    fits -- "yes" --> answer["Title, link, last change, the facts asked for, and the offer to update an old copy"]
    fits -- "no, or no copy to use" --> live["/roj goes on with roj route: when the words ask for the wiki and a lookup is set, it offers the search of the live wiki"]
```

**A copy of a Confluence space** ([usage](usage.md#a-copy-of-your-confluence-space), [ADR-0049](adr/0049-a-private-copy-of-a-space.md)) is such a folder too.
`roj wiki update` makes it, all or nothing:

```mermaid
flowchart TD
    run["roj wiki update"] --> repo{"Is the repository private, and empty or this copy?"}
    repo -- "no" --> stop["Nothing is written; the reason is said"]
    repo -- "yes" --> list["List every page: version, pages above, who may read it"]
    list -- "a request fails, or the list is not whole" --> stop
    list --> choose["Leave out restricted pages and all below them"]
    choose --> read["Read the text of new and changed pages; one the wiki cannot give is left out, or stays as the last copy has it"]
    read --> scan["gitleaks checks every file; a page with a finding is left out"]
    scan -- "gitleaks is missing or cannot run" --> stop
    scan --> push["Replace the branch's one commit, if nobody else did meanwhile"]
    push -- "someone did" --> stop
    push --> use["This computer searches the new copy"]
```

What stays afterwards: the journal line gains `"wiki":"hit"` or `"wiki":"miss"`, and `roj stats` adds one to its count.

### Search lines

The AI in the chat gives each page the words people type for it ([ADR-0048](adr/0048-search-lines-written-by-the-users-ai.md)).

```mermaid
flowchart TD
    ask["You ask for search lines, or say yes to an offer"] --> next["roj wiki lines next"]
    next -- "the first lines of a wiki" --> yes{"So many pages, about so many tokens: go on?"}
    yes -- "yes" --> show
    next -- "new and changed pages only" --> show["Shows the start of the next pages, about 20,000 characters"]
    show --> write["The AI writes one line a page"]
    write --> save["roj wiki lines save checks each line"]
    save -- "a link, a secret, an unknown page" --> refused["Refused with the reason; the page still needs a line"]
    save -- "good" --> kept["Kept; the page is found by those words too"]
    refused --> next
    kept --> next
```

## 17. A Jira ticket as the input

With jira-cli set up ([usage](usage.md#your-jira-tickets)), a request that names a ticket or the sprint reads it first ([ADR-0056](adr/0056-jira-tickets-by-two-reads.md)).

```mermaid
flowchart TD
    need["You name a ticket, or ask what is assigned to you this sprint"] --> route["roj route puts the ticket step first, before any skill you named"]
    route --> ask{"The plan's question names what is read: go?"}
    ask -- "go without the ticket" --> skipped["Step skipped, with the reason"]
    ask -- "go" --> yes["Two yeses recorded: the plan's and the step's"]
    yes --> read["roj ticket read or roj ticket sprint: one read of Jira each"]
    read -- "no answer, no such ticket, or no sign-in" --> skipped
    read --> kept["The step keeps the keys and nothing else"]
    kept --> next["The next skill works from the ticket's text, in the chat"]
    skipped --> paste["You paste the text, or go on without it"]
    paste --> next
```

**The plan.**

```text
Roj: Plan:
  1 ticket  jira, PROJ-1234     asks first
  2 build   sb
Go? Step 1 reads PROJ-1234 from Jira with your sign-in, then step 2 gives it to sb.
You can also change a step, page, or stop.
```
