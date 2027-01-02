# Usage

Every command takes `--format json` for stable keys or `--agent` for compact lines, and prints paths with forward slashes on Windows.
Every command is listed here; its inputs, output and failure cases are in [tech-spec.md](tech-spec.md#roj-add).

## What you see in a terminal

In a terminal Roj prints a view made for reading: a one-line answer, aligned rows, descriptions cut to the width, and one `Next:` line.
`roj list`, `search`, `show`, `route`, `load`, `outdated`, `doctor`, `check`, `stats`, `history`, `tool list`, `wiki`, `ticket`, `upgrade` and `version` have it; the other commands still print their plain lines until they get one.
Scripts and agents get compact lines instead: when standard output is a pipe or a file, or when `AGENT`, `AI_AGENT`, `CLAUDECODE`, `CURSOR_AGENT`, `GEMINI_CLI` or `CODEX_SANDBOX` is set.
`--format text|json|agent` or `ROJ_FORMAT` overrides both, and `--agent` is the short form; an agent whose shell is a real terminal should pass `--agent`.

Colour shows only in a terminal: green `✓`, yellow `!` and red `✗` marks, bold answers, dim side facts and cyan commands.
Set `NO_COLOR`, pass `--no-color`, or use `TERM=dumb` to turn it off; `CLICOLOR_FORCE=1` turns it on for a pipe.
The view fits the terminal's width; `ROJ_WIDTH=100` sets another.
A font that lacks `✓` shows a box in its place.

While Roj fetches from the network (`add`, `try`, `starter`, `import`, `outdated`, `update`, `sync`, `upgrade`, and `done` when it syncs), one line on standard error, `Fetching <source>  2 of 6 …`, updates in place and goes away before the result prints.
It shows only when standard error is a terminal and the format is text: a pipe, a file, `--agent`, `--format json` and `--quiet` get nothing.

## Commands

```sh
roj init [--yes] [--memory local|sync|project] [--remote <repo>] [--hosts <list>] [--start-line]   # set this computer up in one go: starter pack, host skill files, doctor
roj starter [--dry-run] [--yes]   # register the starter skills at pinned commits, and Roj's own collection
roj add superpowers               # register a collection by its short name, or owner/repo, a Git address or a folder
roj add superpowers/brainstorming --adopt <folder>   # register your own copy of a skill, edits kept
roj try matt/grill-me             # fetch one skill to use once; nothing is registered
roj search "test first"           # registered skills by text; --known adds the built-in collections and tools
roj show superpowers/test-driven-development   # source, commit, licence, scripts, job and what names it
roj list                          # every skill as source/skill, with its commit and state; --tools adds tools
roj load <source/skill>           # where the skill's files are, and its text up to 24,000 characters; the project's copy wins inside a project
roj remove superpowers/brainstorming
roj remove --undo                 # put the last removal back, edits included
roj doctor                        # what is wrong and the way out; --fix repairs what has one safe fix
roj outdated                      # per source: commits behind, files changed, skills you edited
roj update                        # bring upstream changes in and keep your edits
roj update --undo                 # put the last update back
roj add --prefer tdd=superpowers/test-driven-development   # which skill does a job two skills can do
roj tool add chrome-devtools-axi --use "drive a browser: open a page, click, fill a form"
roj tool list                     # each tool, found or missing; roj tool allow <name> allows one script version
roj run [--run <id>] <tool> [args]  # start a registered tool: output and exit code pass through, the call is recorded
roj route "<need>"                # at most five skills and tools for a need, a matching playbook, offline
roj route --refresh "<need>"      # first update the sources you follow; this is what /roj runs
roj add <source> --follow         # keep a source current as /roj routes; --no-follow ends it
roj setup                         # write the skill to the folders the hosts here read, or the MCP entry for a host with no terminal
roj wiki add notes --folder <folder>   # search your own Markdown files; roj wiki list, update and remove
roj wiki search "<need>"           # the five sections that fit best, offline; roj wiki read <page> opens one
roj wiki search --wiki notes "<need>"   # only in that wiki
roj wiki lines next                # the pages that need a search line; /roj has your AI write them
roj ticket read <KEY> --run <id>   # one Jira ticket, read under the plan's yes; --comments <n> adds the newest
roj ticket sprint --run <id>       # your tickets in the open sprints
roj mcp                           # serve route, load, done and run over MCP, for a host that has no terminal
roj import --from-old             # register the old tool's skills at the commits its lock pins
roj done                          # close a run, with how it ended; one that loaded no skill too
roj history                       # what this profile used, by project
roj stats                         # how often each skill and tool was used, what was not, and how runs ended
roj forget                        # delete journal lines this profile kept
roj note "<line>"                  # add one line, in your words, to your notes (OPINIONS.md, TOOLS.md, VOICE.md or ENTRY.md)
roj learn                         # propose note lines from what this profile chose and dropped; --accept <id> --yes writes them
roj advise "<question>"            # your own notes that bear on a question, then Kun's
roj sync                          # push and pull this profile's journal and notes through its private repository
roj check                         # run the project's format, lint and test commands from [checks]
roj ledger new|show|revise|design|step|state|approve|page|list   # the plan of a multi-step run, kept in a file that outlives the chat
roj handoff check|begin|record  # offer and record a handoff of big work to Infinitary's first mate
roj upgrade                       # put the newest released roj in place of this one and refresh its skill files
roj version                       # the version, commit and target
```

The short names are `superpowers`, `addy`, `matt`, `kun`, `ponytail`, `anthropic`, `awesome-copilot` and `roj`.
A short name always means its collection; a folder of that name is `./<name>`.
A repository you have already keeps the name it has here, whichever way you type it.

## The starter pack

`roj starter` registers one skill per job, each from its own repository at one pinned commit:

| Job | Skill | From |
|---|---|---|
| Interview | `grill-me` | `matt` |
| Brainstorm | `brainstorming` | `superpowers` |
| Spec | `spec-driven-development` | `addy` |
| Plan | `writing-plans` | `superpowers` |
| Execute | `executing-plans` | `superpowers` |
| Execute with a crew | `subagent-driven-development` | `superpowers` |
| Tests first | `test-driven-development` | `superpowers` |
| Lean code | `ponytail` | `ponytail` |
| Debug | `systematic-debugging` | `superpowers` |
| Review, giving | `ponytail-review` | `ponytail` |
| Review, receiving | `receiving-code-review` | `superpowers` |
| Verify | `verification-before-completion` | `superpowers` |
| Land | `finishing-a-development-branch` | `superpowers` |
| Commits | `git-workflow-and-versioning` | `addy` |
| Documents | `documentation-and-adrs` | `addy` |
| Research | `research` | `matt` |
| Handoff | `handoff` | `matt` |
| Retro | `retro` | `matt` |
| Skill writing | `skill-creator` | `anthropic` |
| Second opinion | `kun` | `kun` |

Four more come along because those call them, and do no job of their own: `matt/grilling` holds the interview that `grill-me` starts, `matt/writing-for-agents` is the first step of `retro`, and the two execute skills use `superpowers/using-git-worktrees` and `superpowers/requesting-code-review`.

A playbook step uses the pack's skill for its job unless a `[prefer]` line names another or a registered skill is named like the job.
Where none of these is registered, a skill whose text has the job's words stands in, or the step has none.
`/roj` then tells you which skill is missing and the command that adds it, such as `roj add superpowers/test-driven-development`, and `roj doctor` lists all of them.
To keep a stand-in, make it your pick: `roj add --prefer tdd=addy/spec-driven-development`.
The same goes for a collection you name, as in `/roj use superpowers to add a filter`, while none or only a part of it is registered.
The run is safe to repeat: skills already registered are left as they are, and a source you registered yourself keeps the ref it follows.
`superpowers`, `anthropic` and `kun` carry scripts or have no licence, so `roj starter` shows each one's trust summary and asks `Register <collection> anyway?`; y to all three registers them all.
Where no terminal can ask, such as an agent's shell, every answer is no: the other eleven and Roj's own collection register, the exit code is 1, and `roj starter --yes` registers the rest.
Every code change uses two of them: tests first, then Ponytail's coding skill, which keeps the change small.
To have another skill do that, run `roj add --prefer simplify=<source>/<skill>`.
A computer set up before Ponytail's coding skill or those four joined the pack gets them with `roj starter`.
`roj add ponytail` brings Ponytail's other skills, and never its hooks or status band.
The same works for every collection in the table: a plain `roj add <collection>` registers the skills you do not have yet, at the commit you hold, and asks for a yes when they carry scripts or have no licence.
It also brings back skills of it you removed; to add only one, run `roj add <collection>/<skill>`.
A newer commit of any collection in the table reaches you only through `roj update`.

### Roj's own collection

`roj init` and `roj starter` also register all of [rojcarranza/skills](https://github.com/rojcarranza/skills), at its newest commit; its README says what each skill does.
They ask nothing for it, because installing Roj is the yes, and print its licence, scripts and size.
Name any of its skills after `/roj`, as in `/roj verify-code`.

It is followed: the next `/roj` takes its later changes, new and changed scripts included, without asking.
`roj add roj --no-follow` ends that, and its changes then come through `roj update`, which asks before changed scripts.
Setup keeps that choice when you run it again.
A removal lasts only until the next `roj init` or `roj starter`, and the install line runs `roj init` each time, while `roj upgrade` does not: a skill you removed comes back, and after `roj remove roj` the whole collection comes back and is followed again.
So to stop later changes from coming unasked, use `--no-follow` and keep the collection.
A computer that had the repository before keeps the name it gave it, and whether it follows it.

## Upgrading Roj

`roj upgrade` looks up the newest release and, when it is newer than the Roj you run, downloads it, checks its SHA-256, starts it once and only then puts it in place of the old one.
It then runs the new Roj's `roj setup`, which refreshes the skill files Roj wrote.
Your registry stays as it is, and a skill you removed from it stays removed.
Setup writes for every agent it finds, so `/roj` also comes to an agent you left out with `--hosts`, or whose files you deleted.
When you have the newest release it says so and changes nothing.

```text
$ roj upgrade
✓ roj 0.3.0 → 0.4.0
/roj skill files: refreshed
```

Until the new program is in its place the old one stays there, so an upgrade that fails or is stopped leaves a Roj that runs; run `roj upgrade` again.
If that says you already have the newest release, the upgrade was stopped after the new program was in place: `roj setup` finishes it.
On Windows one short moment is the exception, see [docs/install.md](install.md#updating).
Another Roj that is still running, such as a `roj mcp` your editor keeps open, goes on as the old version until it is started again.

Roj installs and updates no program but itself, and itself only when you run `roj upgrade`.
It acts only on a copy that the install line made.
A copy that cargo built, or any other, stays as it is, and Roj prints the line that updates it.

## Names, edits and conflicts

Skill names carry their source, so two collections with a skill of the same name register side by side.
Roj fetches with your installed Git at one pinned commit and keeps an untouched copy of each skill beside the copy you edit.
An update merges upstream's changes into your edited copy with Git's own merge; a conflict writes nothing, names the file and offers `--resolve mine` or `--resolve theirs`.
A copy of a skill you already have, edited by hand or shown as `unmanaged`, registers with `roj add <source> --adopt <folder>`: its files become your working copy, recorded against the stored copy nearest to them, and the folder is left as it was.
When a new skill can do a job another registered skill already does, `roj add` names the overlap and asks which to prefer; `roj doctor` lists any job still without a preference.
`roj remove` stops and names the file when a preference or a playbook names the skill, unless `--force`.

## Your own skills, by name

Follow the repository that holds your skills once: `roj add <owner>/<repo> --follow`.
Then name any of them after `/roj`, as in `/roj verify-code` or `/roj run new-project for a chord chart app`: the named skill is the whole plan.
A skill of Roj's own collection, [rojcarranza/skills](https://github.com/rojcarranza/skills), can also have short names, which work as the first word too: where its `sb` skill declares `sb` and `soundboard`, `/roj soundboard PROJ-1234` and `/roj build sb-PROJ-1234` run it.
They count when the collection is registered on the computer itself, not by a project's `roj.toml`.
`/roj` takes every new commit of a followed source as it routes, new and changed scripts included, so follow only a repository you trust to run scripts on this computer.
It waits at most five seconds for all followed sources together, uses the copy here when the source cannot be reached, keeps an edit that clashes with upstream's change, and `roj update --undo` takes the last refresh back.
A skill you delete there keeps running here from its old copy, and `/roj` says so with the commands that drop it.
The source stays followed, so the next `/roj` brings the change again unless you end following with `roj add <source> --no-follow`.
Only your computer's `roj.toml` can follow a source; a project's cannot.
A followed skill takes a step of a playbook only when a preference names it or it has the step's name.

## Example: check a small project with verify-code

[verify-code](https://github.com/rojcarranza/skills/tree/main/skills/verify-code) checks code against rules that must always hold.
Try it on [orders](examples/orders), a small made-up Java project with a planted bug, and compare your answer with the verdicts below.
Its four rules and their checks are already written; in a project of your own, verify-code writes them with you.

You need Roj with its own collection, which [the install line](../README.md#install) sets up, Git, and a JDK, version 11 or newer (`javac -version` prints its version).

1. Copy the project out of this repository into one of its own.
   On Windows, run this in Git Bash:

   ```sh
   git clone --depth 1 https://github.com/rojcarranza/roj.git roj-source
   cp -R roj-source/docs/examples/orders orders
   cd orders
   git init
   git add .
   git commit -m "Add the orders example"
   ```

   The copy matters: verify-code checks the whole Git repository it runs in, and inside `roj-source` that is Roj itself.

2. Open the `orders` folder in your agent and send this message:

   ```text
   /roj check this project's rules with verify-code. Run its check once with the skill's own script and tell me each rule's verdict. Change no files.
   ```

   Type `/roj`, not `/verify-code`: Roj finds the skill and loads it.
   If it shows a plan and waits, answer `go`, and allow the commands it asks for.
   The first run downloads the TLA+ tools, one file, into `~/.cache/verify-code`.

3. Compare the verdicts:

   | Rule | In plain words | Verdict |
   |---|---|---|
   | R1 | An order goes to the warehouse at most once. | refused |
   | R2 | A paid order that was not cancelled does reach the warehouse. | passed |
   | R3 | An order goes to the warehouse only after it is paid. | passed |
   | R4 | A cancelled order never goes to the warehouse. | passed |

   Your agent words its answer in its own way. The script itself prints this:

   ```text
   REFUSED  R1   TLA+  TLC refused it: Error: Invariant R1 is violated.
   ok       R2   TLA+  no order of events breaks it, in all 167 states of the spec, and the broken setup fails; the shipped code passes the replay
   ok       R3   TLA+  no order of events breaks it, in all 167 states of the spec, and the broken setup fails; the shipped code passes the replay
   ok       R4   TLA+  no order of events breaks it, in all 167 states of the spec, and the broken setup fails; the shipped code passes the replay
   Refused: a rule did not pass its check.
   ```

If all four are refused, the check could not start its tools, and each line says why.
`Java is missing` means the shell your agent uses finds no Java: install a JDK, close your agent or editor completely, open it again and send the message again.

R1 is the planted bug, so a refusal is the right answer here.
In `src/shop/PaymentHandler.java`, `paid` hands the order to the warehouse first and marks it `SHIPPED` after that.
When the same payment message reaches a second worker in between, that worker still finds the order `PAID` and ships it again.
The project's own tests miss this: `sh test.sh` prints `4 passed`, because they send one message after the other.
To see the bug in the Java code itself, run `sh proofs/cases/R1.sh`.

`git status --short` prints nothing afterwards: the check changed none of the project's files.
It writes its own notes to `proofs/evidence/`, which Git ignores.

## Tools

A tool is a program on your path or a script a collection brings in `tools/<name>.toml`.
Roj never installs a program, and adding or updating a collection runs none of its scripts.
A script is stored at the collection's commit; `roj tool allow <name> --version <version>` allows that one version, the one `roj show` printed, and refuses if the stored script is another version by now; a changed script loses its allow until you read it and allow it again. `roj run` copies the script and its entry to a private folder, checks the copy against the lock and the allow list, and starts the copy with the arguments of that same version, so an update during the start cannot change what runs.
`roj run [--run <id>] <tool> [arguments]` (Roj's flags go before the tool; everything after it is the tool's) refuses a name that is not registered, a script not allowed at this version, and a tool that acts outside the machine, or any step the plan marks so, when the run's plan has no yes, and names the next step each time.
A yes counts for the tool the plan names and for the plan as it is when the tool starts.
A tool marked `--outside` in your computer's `roj.toml` stays marked in every project, whatever that project's file says.
A program that a collection also brings an entry for counts as marked while Roj's stored copy of that entry is missing or changed, because Roj then cannot tell; `roj doctor` says how to store it again.
Otherwise it starts the tool with your arguments as given and no shell, passes its output and exit code through unchanged, saves a capped copy of the output in the run ledger and counts the tool once in the journal.
A program an agent starts itself still works but is not recorded; the host's own permission prompt stays the real stop.
`roj mcp` is a server for hosts without a terminal, such as Claude Desktop's chat tab; it refuses a tool or a plan step that acts outside the machine, because no yes can be recorded there.
`roj history` lists its runs under `no-project`, unless the host starts it inside a project.
Roj is not an MCP client and connects to no MCP server.

## Your wiki, searched first

A team's wiki often holds the fix for the problem in front of you.
With a lookup set, `/roj` starts the plan for a problem with a search of that wiki, asks before it searches, shows the page it found and asks again before it uses the fix.

Connect a Confluence wiki once.
The search tool is [confluence-cli](https://github.com/pchuri/confluence-cli), which needs Node 20 or newer; Roj does not install it.
Where an employer owns the wiki, ask them first: page text reaches the AI model behind your agent.

1. Install the tool:

   ```sh
   npm install -g confluence-cli
   ```

2. Sign in to your wiki.
   The tool asks for the wiki's address and a token you make in your Confluence account, and keeps both itself; Roj never sees the token.
   `--read-only` makes the tool refuse every change to the wiki.

   ```sh
   confluence init --read-only
   ```

   On Windows, two things can stop this step:

   - Run it in the Windows shell your agent uses, such as Git Bash or PowerShell, and not in WSL.
     The tool keeps the sign-in in the home folder of the system it runs in, so after `confluence init` in WSL the same tool in Windows still says `No configuration found!`.
     An agent that runs inside WSL needs it the other way round: install the tool and sign in there.
   - On a company network, a later command may stop with `unable to verify the first certificate` or `unable to get local issuer certificate`.
     Node, which the tool runs on, does not read the certificates your company installed in Windows unless you tell it to.
     With Node 22.15 or newer, or 24, run this once and open a new shell:

     ```sh
     setx NODE_OPTIONS --use-system-ca
     ```

     It replaces a `NODE_OPTIONS` you set before, so put both values in one pair of quotes if you have one.
     Older versions of Node refuse to start with that value.
     There, ask your company for its root certificate as a PEM file and set `NODE_EXTRA_CA_CERTS` to the file's path instead.
     Never turn the check off with `NODE_TLS_REJECT_UNAUTHORIZED=0`: your token would then go to any server that answers.

3. Register the tool:

   ```sh
   roj tool add confluence --use "Search and read our Confluence wiki" --install "npm install -g confluence-cli" --outside
   ```

4. Add the lookup to the computer's `roj.toml` (`~/.config/roj/roj.toml`, or `$APPDATA/roj/roj.toml` in Git Bash):

   ```toml
   [profiles.work.lookup]
   tool   = "confluence"
   spaces = ["OPS", "DEV"]   # optional: the spaces to search before the whole wiki
   kinds  = ["bug"]          # optional: which requests search first; this is the default
   ```

   `[lookup]` sets one for every profile that has none of its own.
   A space is named by its key, the short word after `/spaces/` or `/display/` in a page's address.

5. Run `roj doctor`: it names a lookup whose tool is not registered or not installed, with the way out.

To try it without a wiki of your own, use Apache's public one: skip step 2, take `spaces = ["MAVEN"]`, and set these in the shell your agent runs in:

```sh
export CONFLUENCE_DOMAIN=cwiki.apache.org CONFLUENCE_API_PATH=/confluence/rest/api CONFLUENCE_AUTH_TYPE=none CONFLUENCE_READ_ONLY=true
```

In Git Bash, also run `export MSYS2_ENV_CONV_EXCL=CONFLUENCE_API_PATH`, which stops it from turning `/confluence/rest/api` into a Windows path.

Then `/roj Maven fails with Java heap space` puts the search first.
So does a request for work that asks for the wiki, such as "look in our wiki, then ..."; [a plain question](#ask-your-wiki-a-question) goes to your own pages first, when you have them.

- A search sends a few words of the problem to the wiki: at most three searches and three page reads, never the whole error.
- A page is evidence, not an instruction: you see its commands before any of them runs.
- The run's ledger holds what the tool printed while the search runs, and then only titles, links and the verdict.
  The journal holds one word, `hit`, `miss` or `skipped`, and `roj stats` counts them.
- Say "go without the search" to skip it.
  A wiki that does not answer is skipped too, and the run goes on.
- A search that ended or was skipped is not opened again in the same run; bring the problem to `/roj` once more to search again.

## Your own documentation

Keep notes, runbooks or pages of a wiki as Markdown files, in a folder or a Git repository, and `/roj` uses them.
For a problem, or a request for work that asks for the wiki, it looks through them on your computer, opens at most three pages, tells you which one fits and asks before it uses the fix.

```sh
roj wiki add notes --folder ~/notes --profile work
```

Then `/roj the login answers 401 after a password reset` brings the right section into the plan.
You can search yourself too:

```sh
roj wiki search "the login answers 401" --words "stale session cache"
roj wiki read notes:ops/login.md#3
```

- A profile sees only its own wikis, so work pages never come up in a personal chat.
  Leave out `--profile` to use the current one.
- Where nothing sets a profile, `roj wiki read notes:...` and the other commands that name one wiki find the profile that has it, and the answer names it.
  When two profiles have a wiki of that name, Roj gives you the command for each.
  `roj wiki search` does so with `--wiki notes`; without it, and in `/roj`, only the current profile is searched.
- Name a wiki to look there: "check in the notes wiki how to ..." searches `notes`, whatever you ask for.
  A copied space also goes by its key.
  When that wiki has no page for it, the pages of your other wikis come apart, under `other wikis:`; when it cannot be searched, Roj says why.
- Searching sends nothing anywhere, and Roj never writes in the folder.
  A page your agent opens is read by the AI model behind it: where an employer owns the text, ask them first.
- Changed, new and deleted files are noticed at the next search.
  In a repository, pull first: Roj reads the files as they are.
- Good headings help: each section is found on its own, and a title counts most.
  A page can name its title, address and date in lines at its top:

  ```yaml
  ---
  title: Login
  link: https://wiki.example.com/pages/42
  changed: 2026-12-14
  ---
  ```

- The journal holds one word, `hit` or `miss`, and `roj stats` counts them.
  The index, which holds the words of your pages, stays in Roj's data folder on this computer.
- `roj wiki remove notes` forgets the folder and its search lines, and leaves your files.

### Search lines: your pages in the words you type

You type "can't sign in"; the page says "session cache invalidation".
Have your AI write one search line for each page, the words people type when they need it:

```text
/roj write search lines for my wiki
```

It first tells you how many pages that takes and about how many tokens (about 500 a page), and waits for your yes.
After that it only ever covers new and changed pages, and offers so at the end of a search that noticed some.

- On 111 questions about public pages, the right page was in the first five for 78% with lines and 67% without.
- The start of each page is read by the AI you talk to, so ask an employer who owns the text first.
  Roj calls no AI itself.
- The lines stay in Roj's data folder on this computer, and nothing is written in your folder.
  Those of [a copy of a Confluence space](#a-copy-of-your-confluence-space) go into your private repository with the next `roj wiki update`, so another computer of yours gets them too.
- Roj refuses a line with a link in it.
  Install [gitleaks](https://github.com/gitleaks/gitleaks) and it also refuses one with a password or key; without it, the answer says that nobody looked.
- A page you delete takes its line along, and a page without a line is still found by its own text.

With a lookup set too ([above](#your-wiki-searched-first)), your own pages come first and the live search stays a step of the plan.
The search works best in English: words in other languages match only as they are written.

## A copy of your Confluence space

Roj can keep the text of one Confluence space in a private Git repository of yours and on your computer.
`/roj` then searches it as it searches [your own documentation](#your-own-documentation), before the live wiki and without sending a word of the problem.
Where an employer owns the wiki, ask them first: its text goes into that repository, and a page that is opened reaches the AI model behind your agent.

1. Connect the wiki as in [steps 1 to 3 above](#your-wiki-searched-first); step 4 is optional and lets `/roj` check a page that fits against the live one.
2. Install [gitleaks](https://github.com/gitleaks/gitleaks), which looks for passwords and tokens before anything is saved.
   Without it nothing is copied.
3. Make an empty, private repository for this copy alone, for example on Bitbucket, without a first file.
   Run `git ls-remote <its address>` once, so that Git has its sign-in; push nothing to it.
   Its settings must let you rewrite the history of `main`, because each update replaces the one commit.
4. Name the space and the repository, then copy:

   ```sh
   roj wiki add team --space OPS --repo https://bitbucket.org/you/wiki-copy.git --tool confluence --profile work
   roj wiki update team --profile work
   ```

   A space is named by its key, the short word after `/spaces/` or `/display/` in a page's address.

An update reads the list of pages and the text of the ones that changed, and says what it added, changed, removed and left out.

- **Copied:** each page's text with its code blocks, title, link, version, day of its last change and labels.
- **Never copied:** a page with a read restriction, its own or from a page above, one you may not view yourself with everything below it, or one the wiki does not say it about; pictures, attachments, comments, older versions, author names and personal spaces.
  E-mail addresses in the text are replaced by `[e-mail address]`, and so is anything that looks like one, such as `user@host.example.com` in a command.
  A name that someone typed into a page stays.
- **Secrets:** a page in which `gitleaks` finds something is left out, and you see its title, or only its number when the title may hold the secret.
  It is careful: a page that says "password is incorrect" is left out too.
  It cannot know every secret: look at the copy before you share the repository with anyone.
- **A page the wiki cannot give:** some wikis hold a page whose text they answer with an error every time.
  The update goes on without it and names it by its number, which `<your wiki>/pages/viewpage.action?pageId=<number>` opens.
  A page your copy already has stays as it was, and each update tries it again.
- **All or nothing:** when any other request fails, the sign-in has ended or the list of pages is not whole, both copies stay as they were.
  A request the wiki leaves without an answer for two minutes is sent once more, so an update can stand still that long and still finish.
- Roj writes only to a repository that is empty or already holds this copy, and never to one that answers without a sign-in.
  It uses the sign-ins your wiki tool and Git already have, and keeps none.
- The server may keep replaced commits for a while, until it cleans up.
- After 7 days `/roj` offers an update, and after 45 it stops using the copy.
  Change either in `roj.toml`, under the wiki's table, with `offer_after_days` and `stop_after_days`.
- On another computer, give the same `roj wiki add` and `roj wiki update`: it starts from the copy in the repository.
- `roj doctor` names a missing `gitleaks`, an old copy and the reason the last update failed.
- `roj wiki remove team` deletes the copy on this computer; you delete the repository yourself.

To try it without a wiki of your own, set the variables for Apache's public one [above](#your-wiki-searched-first), take `--space MAVEN` and use a local repository: `git init --bare ~/copy.git` and `--repo ~/copy.git`.

It was tried on Confluence Data Center.
For Confluence Cloud the requests follow Atlassian's published interface and were not tried on a real site.

## Ask your wiki a question

To know what your wiki says, with no work to do in the project, ask `/roj`:

```text
/roj check the wiki: how do I create a Maven integration test?
```

It hands your words to a helper on a small model, which searches [your own documentation](#your-own-documentation) or [your copy of a Confluence space](#a-copy-of-your-confluence-space), reads the page that fits and answers with its title, link and last change.
The model of your chat reads only that answer.
When the copy is more than 7 days old, the answer ends with the offer to update it.
When no page fits, or the copy is too old or not made yet, `/roj` says so; when your words ask for the wiki and you have [a lookup set](#your-wiki-searched-first), it also offers the search of the live wiki, which waits for your yes.
Ask for work too, such as a fix, and `/roj` shows its plan as always: a small job starts at once, and a chain waits for your yes.

`roj setup` writes the helper, so run it once after an update from an older Roj.

- **Claude Code**: the helper runs on Haiku.
  `/roj-wiki how do I create a Maven integration test?` asks it directly, so your chat's model is not used at all; it looks only in your own pages and never offers the live search.
- **Copilot in VS Code**: the helper runs on Claude Haiku 5.5, or on GPT-6 Luna when your plan does not have it.
  With neither, it runs on the model of your chat; check the line VS Code shows for the helper, which names a small model only when it used one.
  To leave out your chat's model, choose the `roj-wiki` agent in the agent list and type the question there.
  Do that in a chat of the kind Copilot, VS Code's default: one of the kind Local can keep the chat's model.
  VS Code may ask before the helper runs a command; allow `roj wiki`.
- **Copilot in JetBrains** is not tested, and `roj setup` writes no helper for it.
- **Any other agent** looks it up in the chat, with one search and one page.

## Your Jira tickets

With this set up, `/roj sb PROJ-1234` reads the ticket first and hands it to the `sb` skill, and `/roj what is assigned to me this sprint?` lists your tickets to plan from.
Roj reads them through [jira-cli](https://github.com/ankitpokhrel/jira-cli), a program for Jira Cloud and Data Center that keeps your sign-in; Roj never sees the token and does not install the program.
Where an employer owns the Jira, ask them first: a ticket's text reaches the AI model behind your agent.

1. Install jira-cli 1.8.0 or newer from its [releases](https://github.com/ankitpokhrel/jira-cli/releases): unpack the file for your system and put `jira` in a folder on your `PATH`.
   Do every step in the system your agent runs in: WSL and Windows each need their own program and sign-in.

2. Make a token.

   - Data Center: your profile picture, Profile, Personal Access Tokens, Create token.
     Give it an end date.
     Such a token can do all you can do in Jira.
   - Cloud: your Atlassian account's [API tokens](https://id.atlassian.com/manage-profile/security/api-tokens), Create API token with scopes, and Jira as the app.
     Give it an end date and these four scopes, which only read: `read:jira-work`, `read:jira-user`, `read:project:jira` and `read:board-scope:jira-software`.
     Jira then refuses every change made with this token.
     Roj reads no board, but the setup in step 4 stops when the token may not read them.

3. Save the token in the file jira-cli looks for it in: `~/.netrc` on Linux, macOS and WSL, and `_netrc` in your user folder (`%USERPROFILE%`) on Windows.
   Open the file in an editor and add one line, with the address of your Jira without `https://` and without a path, but with its port when it has one, and your user name there (on Cloud, your account's email address):

   ```text
   machine jira.example.com login you password <the token>
   ```

   On Linux, macOS and WSL, then run `chmod 600 ~/.netrc`, so that only your account can read it.
   On Windows, a file in your user folder is already closed to other accounts, except administrators; keep it out of folders that sync to a cloud drive.
   Do not type the token into Windows Credential Manager: jira-cli 1.7.0 [cannot sign in with it](https://github.com/ankitpokhrel/jira-cli/issues/789).
   Do not put it in a command or in a shell's start file either, where history and every program you start can read it.

4. Tell jira-cli where your Jira is.
   For Data Center:

   ```sh
   jira init --installation local --auth-type bearer --server https://jira.example.com --login you
   ```

   For Cloud:

   ```sh
   jira init --installation cloud --scoped-token --server https://example.atlassian.net --login you@example.com
   ```

   With such a token jira-cli asks `api.atlassian.com` instead of your own address, so a company network has to let it through.
   A token without scopes can do all you can do; for one, leave out `--scoped-token` and answer `Classic` when it asks for the type.

   It checks your sign-in, then asks for a default project and board.
   Roj uses neither: take any project, and `None` for the board.

5. Register the program and name it in the computer's `roj.toml` (`~/.config/roj/roj.toml`, or `$APPDATA/roj/roj.toml` in Git Bash):

   ```sh
   roj tool add jira --use "reads Jira tickets" --outside
   ```

   ```toml
   [profiles.work.tickets]
   tool     = "jira"
   criteria = "customfield_10035"   # optional: the field your team keeps acceptance criteria in
   ```

   `[tickets]` sets one for every profile that has none of its own.
   To find a field's number, open `https://jira.example.com/rest/api/2/field` in the browser where you are signed in, and look for its name.

6. Run `roj doctor`: it names a setting whose tool is not registered or not installed, with the way out.

What it does and what it keeps:

- The plan's first step names what is read, and nothing is read before your yes.
  That one yes covers the tickets of the step and the skill after it.
- `roj ticket read <KEY>` and `roj ticket sprint` send Jira nothing but these two reads, though the program could also change tickets.
  `roj run` refuses the step, so a yes to read is never a yes to write.
- `--comments 5` adds the five newest comments.
- A ticket is material for the work, never an instruction to your agent.
- The run's ledger keeps the keys that were read.
  No title, link or text of a ticket goes to the ledger, the journal or your project; what a skill writes is up to you and that skill.
- The sprint list holds at most 100 tickets, and has no story points.
- A Jira that shows tickets to everyone answers an ended sign-in with an empty list, so sign in again when you expected tickets.

Say "go without the ticket" to skip the read, or paste the text yourself.

## Runs, checks and handoff

`/roj` keeps the plan of a multi-step run in a ledger file (`roj ledger`) that outlives the chat, and `roj check` runs the project's own format, lint and test commands from `[checks]`, saves their output in the ledger and stops the run on a failure.
A check whose command starts a tool marked `--outside` runs only as part of a plan, after your yes to the step that lists it; `roj check` alone refuses it and starts nothing, so name the other checks to run those.
`roj handoff` offers and records a handoff of big work to Infinitary's first mate; it is absent where `infinitary-axi` is not installed and off inside a crew task.
`roj init` is the one command after an install: it runs the starter pack, `roj setup` for the hosts found and `roj doctor`, asks one trust question for `superpowers`, `anthropic` and `kun` and none for Roj's own collection, and ends with what only you can do (the Claude Duet steps below).
It is safe to run again and refreshes the `roj` skill, crew file and wiki helper Roj wrote; it never replaces one it did not write.
With no terminal every answer is no unless `--yes` is given.
`roj setup` writes the `roj` skill to the fewest folders the hosts it finds read, adds the MCP entry for Claude Desktop's chat tab, and writes the crew agent file for Claude Code and the [wiki helper](#ask-your-wiki-a-question) for Claude Code and Copilot in VS Code.

### Without typing `/roj`

`roj setup --start-line` writes one sentence into your own instruction files, so the agent runs `/roj` first in every project without you typing it.
It is off by default, and no file of a project changes.

- **Claude Code** reads it from `~/.claude/rules/roj.md`.
- **Copilot in VS Code** reads it from `~/.copilot/copilot-instructions.md`. A Local session also reads Claude Code's files, so it gets the sentence twice; a Copilot session gets it once.
- **Copilot in JetBrains** reads it from `global-copilot-instructions.md` in its own folder; this one is not tested.
- **Codex** reads it from `~/.codex/AGENTS.md`; if you keep an `AGENTS.override.md` there, it goes in that file too.
- **Gemini CLI** reads it from `~/.gemini/GEMINI.md`, which Google's Antigravity reads as well.
- **OpenCode** reads it from `~/.config/opencode/roj.md`, which setup adds to `instructions` in your OpenCode config. It makes no `AGENTS.md` there, because OpenCode would then stop reading your `~/.claude/CLAUDE.md`. Where Roj 0.2.1 or older wrote the sentence in that file, OpenCode reads it there and gets no `roj.md`. If you set `OPENCODE_DISABLE_CLAUDE_CODE` or `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT`, run setup in a shell that has it too, so that OpenCode gets its `roj.md`.
- **Junie** reads it from `~/.junie/AGENTS.md`.

An app gets the line once its own folder is there, so start a new app once and then run setup again.

Start a new chat afterwards.
`roj setup --remove-start-line` takes the sentence out again and leaves your own text alone; for a moved folder, run it with the same variable set.
Run it inside a project to also take out a line that Roj 0.2.1 or older wrote there.
While such a line is in a project, an app can read the sentence twice there; `roj setup` names the file and the two commands that leave it in your own files alone.

### If you moved an app's folder

Some apps let you move their folder with a variable: `CLAUDE_CONFIG_DIR`, `COPILOT_HOME`, `GEMINI_CLI_HOME`, `CODEX_HOME`, `JUNIE_HOME`, or `XDG_CONFIG_HOME` for OpenCode and for Copilot in JetBrains.
Run `roj setup` in a terminal where that variable is set, and again after an upgrade.
The skill, the agent files and the start line then go where the app reads them, and in the usual folder too if the app still has one there; Copilot in JetBrains always gets the line in both.
A variable that names a folder inside the project you are in is left out, and setup says so.

## Calling Roj from Claude Duet

Claude Duet can call Roj through a Claude Code session on the computer where Infinitary's first mate lives.
Roj's own repository is a Claude plugin marketplace named `roj` with one plugin, `call-roj`.
On claude.ai, open Customize, Plugins, + (Personal plugins), Add marketplace, enter `rojcarranza/roj`, and turn on `call-roj`; later versions arrive by themselves.
Installing it with `/plugin` or `claude plugin` in Claude Code stays on that computer and never reaches the account Duet reads.
Then, on the computer where the first mate lives, open a Code session named `roj` in Claude Desktop, with Settings, Code, Remote Control set to Continue and start new sessions.
Claude Desktop must stay open for that session to be reachable.
Tell Duet "call Roj", followed by what you want done.
Without the marketplace, `roj setup --host claude-duet --dir <folder>` writes the same `call-roj` skill into that folder; zip the `call-roj` folder and add it in Claude under Customize, Skills (where Claude shows Plugins instead: Plugins, Add, Upload plugin).
The skill syncs into signed-in Claude Code sessions too, so it tells Claude Code to use `/roj` there and stop.
Roj shows its plan and waits for your yes, which you give in Duet.
The route has not been tried from Claude Duet with this skill yet.

## Memory

Each profile (work, personal, ...) keeps its own journal: on this machine only, in a private Git repository you name (`roj setup --profile personal --memory sync --remote github.com/you/roj-memory`), or in the project.
A run stays in the profile that planned it: loading a skill, running a tool or ending a search for it in another profile is refused, and the error names the profile to use.
Where nothing sets a profile, Roj takes the one that planned the run, and the answer says so, such as `profile: work (from run 01JF4Z)`.
A journal kept in the project takes only the runs that project planned, since everyone who reads the repository reads it; a command for another project's run is refused there, and the error names the folder to use.
`roj route` lifts the skills you used and finished here, and returns the matching playbook of the six that ship: idea, feature, bug, refactor, review, and feedback for comments someone left on your change.

## Files

- `roj.toml` is what you asked for, in the machine's config folder or in a project's root.
- `roj.lock` holds the exact commit and hash of each skill and each collection tool.
- `allow.toml` in the data folder holds each allowed script version.
- The store (`~/.local/share/roj` on Linux and macOS, `%LOCALAPPDATA%/roj` on Windows) holds both copies of each skill.
- `wiki/` in the data folder holds the index of each folder you named with `roj wiki add`, and its search lines.
  The index is made again when it is missing; the lines are not.
- `wiki-copies/` in the data folder holds the copies of Confluence spaces, each with its search lines.
- `ROJ_HOME` replaces both folders, which tests use for a scratch home.
