# ADR-0045: a followed source stays current, and a named skill is the whole plan

Status: written 25 December 2026; in effect once it merges.
Changed 29 December 2026: setup follows Roj's own collection (issue #224).
Changed 30 December 2026: a skill of that collection can declare short names.

## Context

A person who keeps their own skills in a repository wants `/roj` to run any of them by name, in its newest version.
`roj route` picked a named skill only when its text happened to rank first, often inside a playbook beside other skills, and a source changed only when someone ran `roj update`.

## Decision

Following.

- `roj add <source> --follow` writes `follow = true` on the source's line in the computer's own `roj.toml`; `--no-follow` removes it.
- A project's `roj.toml` cannot follow a source, because it arrives with cloned code and following accepts scripts without a yes.
  `roj doctor` says when one tries.
- Following needs the whole collection, so that a skill added upstream arrives.
  Removing one skill of a followed source therefore ends the refresh of the others; `roj remove` and `roj doctor` say so.
- `roj init` and `roj starter` follow one source by themselves: Roj's own collection, [rojcarranza/skills](https://github.com/rojcarranza/skills), when they first register it.
  They print that its later changes, new and changed scripts included, come without asking, and that `roj add roj --no-follow` ends that.
  A registration that is already there keeps its choice, because setup runs again at every update of Roj.
  A removal leaves no registration, so the next setup registers the collection and follows it again; `--no-follow` is the choice that lasts.

Refreshing.

- `roj route --refresh`, and the `route` tool of `roj mcp`, update the followed sources before routing.
  Plain `roj route` stays offline (ADR-0013).
- The refresh takes every change, new and changed scripts included, and names the changed scripts in its answer.
  A new commit that changes no skill or tool is not written, so it uses up no undo record.
- A skill its source no longer has stays as it is here, and the answer names it with the commands that drop it and keep the source followed.
- It plans, locks and applies as `roj update` does, and leaves the same undo record.
- Fetching and waiting for the registry lock end after five seconds.
  Several followed sources share them, one after another, so a slow one can leave the later ones for the next route.
  Debug builds read a test hook, `ROJ_TEST_REFRESH_SECONDS`, which gives a refresh another limit, so that a test does not depend on how fast the computer is.
  An interrupt, terminate or hang-up while it fetches stops Git and all it started, and then ends Roj.
- It never stops a route: a failure is one line, and the copy already here is used.
  An edit that clashes with upstream's change keeps the edit.

Naming.

- When the need names registered skills, they are the whole plan: no playbook is offered, and `next:` loads them in the order named.
- A skill is named by `<source>/<skill>`, `/<skill>`, a hyphenated name as written, `the <name> skill`, the name alone, or `run`, `use`, `call`, `execute` or `load` before the name.
  The hyphens may be spoken as spaces in the last three.
  A name inside a longer skill's name is not a second ask, and one inside a longer word, such as `test` in `run test-suite`, is none.
- Git Bash on Windows takes words that start with a slash for a path, and can hand Roj `C:/Program Files/Git/new-project` for `/new-project`.
  Roj gives the slash back in every need it is passed, so `/<skill>` names the skill there too.
- A name two sources ship goes to the one a preference line names; with none, or with two, `roj route` answers `ask_which:`.
- A skill of Roj's own collection can declare short names, words that always mean it, in the header of its `SKILL.md`:

  ```yaml
  metadata:
    roj-names: sb soundboard
  ```

  Each counts in every form above, as the skill's own name does.
  It also counts as the first word of a need (`sb PROJ-1234`), and before a hyphen and a Jira ticket's key (`build sb-PROJ-1234`, also with `.md`), because a skill can keep a page of that name for each ticket.
  Anywhere else it is an ordinary word: "fix the soundboard button in the mixer" names no skill.
- Only a skill whose `roj.lock` line has the address of [rojcarranza/skills](https://github.com/rojcarranza/skills), under whatever name it is registered, and whose copy was written from the commit on that line, declares anything.
  What another source declares changes nothing, or any collection could take the needs that start with an ordinary word such as `fix`.
- A short name that is also another source's skill is a name two sources ship; `<source>/<skill>` always means the skill of exactly that name.
- A followed skill fills a playbook step only when a preference names it or it has the step's name.
  It is still a candidate.

## Alternatives considered

- Refresh on every `roj route`: the offline promise of ADR-0013 would depend on the registry's content.
- A background job: a program to install and watch, and nothing says which version a run used.
- Follow from a project's `roj.toml`: cloning a repository would be enough to run its scripts.
- Leave Roj's own collection to `roj update` like every other: changed scripts would wait for a yes, but most computers would keep an old version; the owner chose the newest for everyone.
- Short names from any skill: a collection someone tries once could answer for `fix` or `review`, and the person would not see why.
- A table of short names in the program or in `roj.toml`: the name belongs to the skill and must arrive with it, without a new version of Roj or a line per computer.
- A short name anywhere in a need: "the soundboard button" would run a skill nobody asked for.
- Ask before changed scripts: the person who asked for this chose to take every change.

## Consequences

A need that starts with a short name runs that skill, also where the word was meant plainly ("soundboard is too loud"); starting with another word ("the soundboard is too loud") avoids it.
A new short name in Roj's own collection should therefore be a word that rarely starts a need.
The address in `roj.lock` is taken as written: a cloned project can pin the collection at a commit that GitHub serves for it from a fork.
Such a skill registers only when the person installs that project's skills, and can then declare names in that project.

Whoever can push to a followed repository can change the scripts an agent may run on this computer, with no yes.
Follow only a repository you trust that far.
For Roj's own collection this holds on every computer where setup registered it, until its person ends following with `--no-follow`.
`roj update --undo` restores the last refresh until a later update or refresh replaces the record.
A refresh that brings a change replaces the record of an earlier `roj update` in the same way, so that update can no longer be undone.
The source stays followed, so the next refresh brings the same change again unless following is ended with `roj add <source> --no-follow`.
An edit saved in the moment between the refresh's last look and its write goes into that record and not into the working copy.

`proofs/tla/RegistryRace.tla` checks the refresh against another command and a person's edits, and `crates/roj/tests/cli/follow.rs` holds the real program at the same points.
