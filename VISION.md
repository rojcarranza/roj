# Vision

Status: approved 2026-12-27
Size: medium
Joined: 2026-12-27

Roj is the one you talk to when you work with AI coding agents.

You state a need.
Roj restates it, shows a plan, picks the registered skills and tools that fit, and calls the agent's own helpers to do the steps.
It remembers what worked, per profile, so the next pick is better.
It does this today through a slash command in a chat, and from a terminal for managing what is registered.
Later it can do it by voice.

Roj is not an agent and not a model.
It is a small program that keeps the facts exact, and one skill that lets any host agent use them.

## The problem

Agent skills are plentiful and good: whole collections for debugging, planning, review and testing.
They are also a mess to live with.

- A person who uses several collections has to remember which skill does what, and call each by hand.
- Two collections often ship a skill with the same name, and most managers refuse the second one.
- Updating a collection overwrites local edits, or never happens.
- Nothing remembers which skill was used for which kind of need in which project, so every pick starts from nothing.
- The agent a person must use at work is not the one they use on personal projects.
  Work allows one editor agent and its chat; personal projects allow anything.
  The same skills should work in both, with separate histories.
- Listing every skill in every chat costs context and still often fails to trigger the right one.

## What Roj is

One orchestrator skill, `/roj`, over one Rust program, `roj`.

- **The skill is the first mate.**
  It is the only skill a host on your computer lists to its agent.
  In Claude Code your own menu also shows `/roj-wiki`, which asks your wiki through a small model.
  It restates the need, asks the program for a short list, writes a plan, waits for your yes when a yes is needed, runs the steps, runs the project's checks and reports with evidence.
  The thinking is the host agent's.
- **The program is the quartermaster.**
  It registers skills and tools at pinned commits, keeps an untouched copy of each, merges upstream changes with your edits, ranks candidates offline, keeps a journal per profile, runs a registered tool after three checks, and serves the same answers to hosts with no terminal over MCP.
  It never calls a model.
- **Skills are loaded by path.**
  A chosen skill is read from Roj's store.
  Nothing is copied into a host's skill folders except Roj's own skill and that command.

## Principles

1. **One front door.**
   You talk to Roj.
   You do not remember skill names.
2. **A plan before anything runs.**
   For a chain, and for any step that acts outside your machine, Roj shows the plan and waits for your yes.
   A program checks that yes before it starts a tool that acts outside your machine.
3. **Exact things in a program, judgment in the agent.**
   Pins, merges, rankings and consent checks are code with tests.
   Choosing among candidates, and doing the work, is the agent's.
4. **Your files, in plain text.**
   Manifest and lock in TOML, journal in JSON Lines, runs in Markdown.
   You can read, edit and keep them in Git.
   No database.
5. **No dependence on anyone's setup.**
   Roj needs its own program, an installed Git and one host agent.
   It reads no dotfiles.
   It is open source under the MIT licence.
6. **Work and personal stay apart.**
   Each profile has its own journal, its own preferences and its own memory store.
   Work history never ranks a skill in personal projects.
7. **Never more than asked.**
   Roj installs and updates no program but itself, and only when you run `roj upgrade`; it runs no script until you allow that version, stores no password, and overwrites no file it did not write.
8. **Small and honest.**
   Roj says what it cannot do: it is not an MCP client, not a sandbox, and cannot stop an agent from starting a program itself.
   Every limit is written down in the scope chapter of the architecture.

## Where it is going

The first release is the orchestrator skill, the Rust program, a starter pack of nineteen skills, Roj's own collection of skills, five playbooks, tools, profiles, three memory stores, a bridge to Infinitary, and a way off the old tool.

After the first release:

- **Your own notes.**
  Four files, patterned on Kun's published notes (`ENTRY.md`, `OPINIONS.md`, `TOOLS.md`, `VOICE.md`), kept in the root of the place a profile's memory is kept.
  Roj proposes lines from the journal; you approve each.
  Then `/roj advise` can answer from your own experience first.
- **Voice.**
  A spoken way in, as a program of its own that shares Roj's library and keeps speech models out of `roj`.
  The design is written now, in the architecture, so nothing in the first release blocks it.

## What success looks like

- You type `/roj` and a need, and in most requests you see a one-line plan and the work starts.
  In a chain you see the plan and answer yes.
- You add a collection with one command and its updates arrive without losing your edits.
- A clean computer goes from one install command to a working slash command, on macOS, Linux and Windows, in Git Bash and in WSL Ubuntu.
- At the end of a month, `roj stats` shows which registered skills you never used, and `roj remove --unused` clears them.

## What Roj is not

Roj does not replace your editor agent, does not host models, does not install your tools, and does not try to be a skill marketplace.
It is the layer between you and the skills you chose.

## Where to read next

- [docs/PRD.md](docs/PRD.md): what Roj must do, requirement by requirement, and where each came from.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): the parts and how they fit, the hosts, memory, the bridge, voice and the scope limits.
- [docs/flows.md](docs/flows.md): the request flow, run states, and every other flow step by step.
- [docs/tech-spec.md](docs/tech-spec.md): files, commands with inputs, outputs and failure cases, the Rust design, gate, releases and the move from the old tool.
- [docs/adr/](docs/adr/README.md): the design records, one decision each, including every Rust pick.
- [docs/BUILD-PLAN.md](docs/BUILD-PLAN.md): the rules still to prove, one piece each.
