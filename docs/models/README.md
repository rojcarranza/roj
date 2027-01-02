# TLA+ models of Roj's design

Ten small [TLA+](https://lamport.azurewebsites.net/tla/tla.html) models check every order of steps in parts of Roj's design, looking for orders that reach a bad state.
Seven came from a review of the design at commit `808f378`; 20 kinds of bad order were found, 11 of them reproduced with the real program in scratch homes.
The models here are in their **fixed form**: each one models the design change that removes the bad orders, and TLC finds no violation.
The fixes for `RojSync`, `RegistryRace` ([ADR 0037](../adr/0037-registry-lock-and-intent.md)), `RojLedger`, `RojHandoff`, `RojSetup`, `RojLookup`, `RojOutside` and `ToolAllowRun` are built, so their fixed form describes the current code; for `RojVoice` it is still the intended design.
The eighth, `FirstMate`, came later and asks whether `/roj` and the separate `/firstmate` command can both send one request to Infinitary's first mate.
The ninth, `RojLookup`, follows one run that searches the person's wiki first ([ADR 0046](../adr/0046-a-known-fix-first.md)), from the plan to the end of the run.
The tenth, `RojOutside`, follows whatever acts outside the computer, from the plan to the moment it starts.

`RojLedger.tla`, `RojOutside.tla`, `RojLookup.tla`, `RegistryRace.tla`, `RojHandoff.tla`, `RojSetup.tla` and `ToolAllowRun.tla` live in `proofs/tla/`, because they also check rules R1, R2, R3, R4, R5, R7 and R8 on every pull request ([ARCHITECTURE.md, chapter 16](../ARCHITECTURE.md#16-rules-to-prove)); their configs for the script below stay here.
Each other model moves there in the piece that checks its rule.

## Rerun them

```sh
scripts/check-models.sh                 # all 55 configs, about ten minutes on four cores
scripts/check-models.sh RojLedger       # any config whose name contains the text
scripts/check-models.sh --large         # the config too large for every night; see RojLookup below
```

It needs Java 11 or newer.
On first use it downloads TLC (`tla2tools.jar`, release 1.7.4) into `~/.cache/roj/` and checks it against a pinned hash; set `TLA2TOOLS` to use your own jar.
It exits non-zero and prints TLC's trace when an invariant fails.
It is not part of the gate: the sync model alone has 11.9 million states.
The `models` workflow (`.github/workflows/models.yml`) runs it nightly and on request.

Twenty-four configs named `*.probe-*.cfg` are reachability probes.
Each states an order the fixed model must still be able to reach, such as both registry commands finishing, so TLC must report a violation; the script fails a probe that passes, because a model that stops making progress would otherwise pass every invariant.

## What each model checks

Each model has a switch: `FIX = FALSE` (`Fixed = FALSE` in `RegistryRace`, `LEVEL = 0` in `RojVoice`, `TWICE = "none"` in `FirstMate`, `FIX = {}` in `RojOutside` and `ToolAllowRun`) models the code before its fix (or, for `RojVoice`, the plain design).
Copy a `.cfg`, flip the switch and TLC prints the shortest bad order.

| Model | Configs | Part of Roj | Bad orders found in the as-built form | Fix it models |
| --- | --- | --- | --- | --- |
| `RojSync` | `RojSync.fixed` | `roj sync`, `roj forget --project`, notes | A forgotten run comes back from another computer; forget misses a run not yet pushed; a hand-deleted note line comes back | Synced forget rules each computer applies to its own shard, per-line notes merge keeping this computer's deletions, no `reset --hard` (found from code and Git, outside the model: the project store's `merge=union` brings a forgotten line back, and `git reset --hard` drops hand edits) |
| `RegistryRace` | `RegistryRace.fixed-*` (sixteen scenarios) | `roj add`, `update`, `update --undo`, `remove`, `route --refresh` | Two commands at once both say ok but the slower saves a stale `roj.toml` and `roj.lock`; a kill between install and lock save leaves a skill unmanaged, behind or missing | A registry lock with a re-read under it, plus an intent record the next command rolls back |
| `ToolAllowRun` | `ToolAllowRun.fixed`, and `R4` in `proofs/tla/` | `roj show`, `roj run`, `tool allow`, `update --yes`, `update --undo` | `roj run` checks the hash then runs by path, so an update in between runs an unallowed version; an allow covers whatever is stored now; undo does not restore an allow. Version 0.2.1: an update undone between two reads of a tool's entry starts the allowed script with the other version's arguments, or without its mark; `roj show` prints one version with the text of another | Run a checked private copy, `allow --version`, keep allows in the undo record, read the entry once for its line and its hash, print the version of the text shown |
| `RojLedger` | `RojLedger.fixed-one-writer`, `RojLedger.fixed-two-writers` | The run ledger and its journal | A background `roj check` saves a stale copy and reopens a stopped or dropped run; `approve` records the current revision, not the one read; an approved run cannot be stopped; `done` writes the journal before the ledger | A lock or version on every save, `approve --rev N`, ledger first, `approved` to `stopped` |
| `RojHandoff` | `RojHandoff.fixed-crash-FALSE`, `RojHandoff.fixed-crash-TRUE` | `roj handoff` to the app | `record` is refused once the app quits, so a sent handoff has no journal line; a record can be dropped; a handoff can be sent twice; for a handoff planned on a ledger, the only kind Roj can refuse, a yes from the setting starts it without the ledger's refusals (`OWN_YES`); without a ledger the yes is the agent's duty; without the listener's refusal a spoken request starts it (`TYPED`) | A begin line, a record that does not need the app, reading the card list before a resend |
| `RojSetup` | `RojSetup.fixed` | `roj setup` | The write replaces a linked `~/.claude/CLAUDE.md` with a plain copy; edits between read and write are lost, also in OpenCode's list; a file the person makes at one of Roj's places after the first look is replaced (`LOOK_AGAIN`) | Write through the person-file path, and look again right before each write |
| `RojVoice` | `RojVoice.fixed` | The voice listener (ADR 0020, built as `roj-voice`; see docs/voice.md). The model is of the design; the built listener takes only a typed yes for an outside step (`LEVEL = 2`) | A second wake session can record the yes for a plan it never read; any voice in the room can approve an outside step | A yes bound to the session and revision that read the plan; an outside step's yes must be typed (`LEVEL = 2`) |
| `FirstMate` | `FirstMate.fixed-*` (five setups) | `/roj`'s `handoff.md`, the voice listener, and `/firstmate` from [rojcarranza/skills](https://github.com/rojcarranza/skills) | One request is sent twice when Claude starts both commands; `/firstmate` sends with no yes when Claude starts it | Each command stops if the other sent the words in that chat (roj also after a try that may have arrived), and `/firstmate` asks first when Claude starts it |
| `RojLookup` | `RojLookup.fixed-two-tools`, `large/RojLookup.fixed-plan-changed-twice` | The wiki search: both yeses, `roj run`, `roj mcp`, `roj check`, `roj ledger` and `roj done` for one run | Version 1.3.0: a step the plan marks as outside starts with no yes when its tool is not marked; an ended search starts again, or moves back and loses its word; `roj check` replaces the verdict; a kill between two saves, or two step commands at once, leave file and journal apart; a killed save leaves page text beside the run's file | The plan's mark asks for the yeses, the tool starts only while the step runs, an ended search keeps its word, `roj check` refuses the step, `roj done` writes the file's word, and a save removes what a killed one left |
| `RojOutside` | `RojOutside.fixed-two-commands`, and `R2` in `proofs/tla/` | The yes of a tool or step that acts outside: `roj run`, `roj mcp`, `roj check`, `roj ledger` and the marks in `roj.toml` | Version 0.2.1: a plan changed or a run stopped between the look at the yes and the start still starts the tool or the next check; a project's own entry hides the machine's mark; a yes for one tool starts another of the same short name; a project's check starts a marked tool with no yes | A second look under the ledger's lock, held until the start; one mark for every entry of a tool; full tool names in the plan; a check that starts a marked tool waits for the yes of the step that lists it |

`FirstMate` assumes that `/firstmate` asks first and stops after a `/roj` send; those two lines live in the other project, and nothing here checks them.
It also assumes that Claude follows a skill's text once it starts it.
The listener's half is tied to the code by a test in `voice/roj-voice/src/run.rs`: every call toward the first mate needs a typed yes.
One known double send stays: with the listener run in a terminal, one dictated request reaches both the chat and the listener, and a typed yes in each sends it twice.
`FirstMate.fixed-terminal` therefore leaves out the sent-once rule, and `FirstMate.probe-terminal-Once` shows that order.

The `Refresh*` setups of `RegistryRace` check the refresh of followed sources ([ADR 0045](../adr/0045-follow-and-run-named-skills.md)), one refresh against one other command or a person's edits: it never writes a source that is not followed, and it loses no edit and no other command's registration.
A person takes no lock, so an edit saved after the refresh's last look and before its move goes into the undo record, not the working copy; `RegistryRace.probe-RefreshEdit-NeverEditedLate` shows that order, and `roj update --undo` brings the edit back until a later update replaces the record.
The tests in `crates/roj/tests/cli/follow.rs` hold the real program at the same points.

`RojLookup` states ten rules in its first comment.
Its nightly config allows everything at once: two tool calls still running, kills, an ended search given another word, a check named for the search, two step commands at once and the lookup taken out of `roj.toml`.
There the plan changes once; the `large` config changes it twice, without those extras.
Only that one can show a step that keeps an old yes after it was changed and changed back, so run it when you touch how a yes is kept.
All seven bad orders were reproduced with the real program; tests in `crates/roj/tests/cli/lookup_orders.rs`, `run.rs` and `mcp.rs` hold them closed, and the walk in `crates/roj-core/src/commands/known_fix_waits.rs` runs the code itself against rules 1 to 6, one command at a time.
The walk has no kill inside a save, which is part of rule 3; the tests in `lookup_orders.rs` hold that part.
The model does not cover two runs at once, longer plans, an agent that calls the step by another name, or which words are searched.

`RojOutside` takes the wait for a yes by itself, for any tool and any step; `RojLookup` goes further for the one step that searches.
`proofs/tla/R2.cfg` changes the plan twice, so it shows a step changed and changed back; the config here has two commands under way at once and changes the plan once.
Each of the four repairs can be taken out alone (`FIX`), and TLC then finds a start with no yes.
All four were reproduced with the real program first; the tests in `crates/roj/tests/cli/outside_waits.rs` hold them closed, and `proofs/cases/R2.sh` runs those.
The model does not cover `roj wiki update`, which starts the wiki's tool with no plan ([ADR-0049](../adr/0049-a-private-copy-of-a-space.md)), or how a mark is read and written (`lookup.rs`, `manifest.rs`, `commands/tool.rs`, `commands/add.rs`).
A mark that only a collection's stored entry gives is lost when that entry cannot be read; the code then counts the tool as marked, which a test in `outside_waits.rs` holds and the model does not show.
Outside Windows, a link to a marked program under another file name counts as another tool, so it starts with no yes until it is marked itself.
The model also leaves out a `[checks]` command edited after the yes, since the plan keeps only the check's name, a `roj.toml` edited while a command is starting, a program an agent starts by itself, or that a project's check reaches through a script or a shell, a yes recorded with no `--rev`, or a change to the plan's `touches` alone, which asks for no new yes.

`ToolAllowRun` takes a version's entry and script as two files, each read in a step of its own, so it shows a command that meets two versions.
Each of its five repairs can be taken out alone (`FIX`), and TLC then finds a bad order; `R4.broken.cfg` has the three of version 0.2.1.
The last two were reproduced with the real program first; `crates/roj/tests/cli/script_versions.rs` holds them closed, and `proofs/cases/R4.sh` runs those tests and the older ones.
The model does not cover a stored file edited by hand while a command reads it, an allow given with no `--version`, or a script that reads other files.

## Limits

- Sizes are small: two computers, two runs, up to three revisions; `FirstMate` follows one chat and one listener with at most two requests.
  A bad order that needs more of them is not covered.
- Each model abstracts the code; a passing model shows the design is sound at that size, not that the code is.
- The models do not test microsecond races or how often an order happens in daily use.
- Nine of the 20 bad orders rest on the model and code reading alone; the rest were reproduced.
