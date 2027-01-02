# Changelog

## 0.2.2

### What stops

- `roj check` alone refuses a check that starts a tool marked `--outside`. Such a check runs only as part of a plan, after your yes to the step that lists it; name the other checks to run those.
- A plan step that names a skill you have not registered is refused before you are asked for a yes.
- Some runs that are already open need a new plan, and Roj says how to revise it: it takes no yes from a step that names a collection's tool by its short name, and `roj check --run` refuses a step approved under 0.2.1 whose check starts a tool marked `--outside`.

### New

- `roj ticket read` and `roj ticket sprint` read one Jira ticket, or your open sprints, through jira-cli, under the plan's yes. Roj sends Jira nothing but these two reads. See [Your Jira tickets](https://github.com/rojcarranza/roj/blob/v0.2.2/docs/usage.md#your-jira-tickets).
- The start line goes to your own files, never to a project's, and now reaches Codex, Gemini CLI, OpenCode and Junie there: `~/.codex/AGENTS.md` (and your `AGENTS.override.md`, if you keep one), `~/.gemini/GEMINI.md`, `~/.config/opencode/roj.md` (added to `instructions` in your OpenCode config) and `~/.junie/AGENTS.md`.
  Claude Code reads it from `~/.claude/rules/roj.md`, Copilot from your personal instruction files.
  An app gets the line once its own folder is there. If you turned the line on before, run `roj setup --start-line` again.
  A line that an earlier Roj wrote in a project's file stays until you run `roj setup --remove-start-line` inside that project.
  That also takes the line out of your own files, so run `roj setup --start-line` after the last such project.
- If you moved an app's folder with `CLAUDE_CONFIG_DIR`, `COPILOT_HOME`, `GEMINI_CLI_HOME`, `CODEX_HOME`, `JUNIE_HOME` or `XDG_CONFIG_HOME`, run `roj setup` where that variable is set, and again after an upgrade: `/roj`, the agent files and the start line then go where the app reads them. Take the start line out there too. See [If you moved an app's folder](https://github.com/rojcarranza/roj/blob/v0.2.2/docs/usage.md#if-you-moved-an-apps-folder).
- When the skill for a job is missing and another stands in, `/roj` and `roj doctor` say so, with the command that adds the missing one.
- Every code change loads Ponytail's coding skill after tests first.

### Fixed

- A tool starts only after your yes to the plan as it stands at that moment, and a collection's script only at a version you allowed.
- Review comments you received go to the skill for answering them, not to the one for giving a review.
- The starter pack's `grill-me` brings the interview it calls, and `retro` and the execute skills get the skills they call.
- A time of day that no clock shows is refused.

### Update

Run `roj upgrade`.
If you have the starter pack, then run `roj starter`: it adds the four new starter skills `matt/grilling`, `matt/writing-for-agents`, `superpowers/using-git-worktrees` and `superpowers/requesting-code-review`, and Ponytail's coding skill where it is missing. `roj upgrade` does not add them.
`roj starter` also registers any other starter skill you removed.
A Roj older than 0.2.1 has no `roj upgrade`: run the pasted line in [Install](https://github.com/rojcarranza/roj/blob/v0.2.2/docs/install.md) once.
On Windows, first close programs that keep Roj running, such as Claude Desktop or an editor.
If cargo installed Roj, run `cargo install roj && roj setup` instead.
To go back to 0.2.1, see [Roll back](https://github.com/rojcarranza/roj/blob/v0.2.2/docs/releases/0.2.2.md#roll-back).

## 0.2.1

### New

- `roj upgrade` upgrades Roj itself: it looks up the newest release, checks the download and starts the new program once before it puts it in place of the old one.
  When you already have the newest release, it changes nothing.
- A request that only asks what your wiki says is answered by a helper on a small model, and `/roj-wiki` asks it directly in Claude Code.
  `roj wiki read` opens one page.
- A request that names a wiki searches that wiki, and `roj wiki search --wiki <name>` searches one wiki only.
- A small bug or feature, at most two source files and their tests, starts at once with a one-line plan; a larger job still waits for your yes.
  A push, an upload or a message always waits for a yes.
- `roj load` prints the skill's text after its path.
- A skill of [rojcarranza/skills](https://github.com/rojcarranza/skills) can declare short names that run it, such as `sb` and `soundboard`.

### Fixed

- `roj wiki update` copies a space when the wiki cannot give the text of one page.
- `roj check` takes the run id of a small job that has no plan.

### Update

A Roj older than 0.2.1 has no `roj upgrade`, so run the pasted line in [Install](https://github.com/rojcarranza/roj/blob/v0.2.1/docs/install.md) once.
On Windows, first close programs that keep Roj running, such as Claude Desktop or an editor, because Windows cannot replace a running program.
From then on, `roj upgrade` brings each later release.
The pasted line also runs `roj init`, which brings back starter skills you removed.
If cargo installed Roj, run `cargo install roj && roj setup` instead, now and for later releases.

## 0.2.0

### New

- Installing Roj brings every skill in [rojcarranza/skills](https://github.com/rojcarranza/skills), so there is nothing to install separately.
  `roj init` asks nothing for that collection and prints its licence, scripts and size.
- That collection stays current: each `/roj` takes its later changes, new and changed scripts included, without asking.
  `roj add roj --no-follow` ends that.
- A computer that already has the repository under another name keeps that name, so no skill is listed twice, and keeps whether it follows it.
- Where nothing sets a profile, a command that names a wiki or a run that only one profile has works in that profile and says so.

### Fixed

- `roj add`, `roj import` and adopting a folder take only a file named exactly `SKILL.md` for a skill, so on macOS and Windows a folder of documents with a `skill.md` is no longer listed.
- `roj done` records a run whose plan loaded no skill, and `roj stats` counts how runs ended.
- `roj wiki add` given again for a copied Confluence space shows the pages of the copy.
- `roj wiki update` sends a request again when the wiki does not answer it, so one lost answer no longer ends the update.
- `roj wiki update` copies a Confluence Data Center space that has pages you may not view, and leaves those out.

### Update

Update the way you installed Roj: run the pasted line in [Install](https://github.com/rojcarranza/roj/blob/v0.2.0/docs/install.md) again, or, if cargo installed it, `cargo install roj && roj init`.
To change from one way to the other, follow [Switching between the two](https://github.com/rojcarranza/roj/blob/v0.2.0/docs/install.md#switching-between-the-two), so that you do not keep two programs.
Your registry and journal stay, and `roj init` brings back starter skills you removed.
The pasted line also replaces a 1.x release it installed, which was numbered before the numbering restarted at 0.1.0.

## 0.1.0

The first numbered release of this line.
Roj released 1.0.0 to 1.3.0 before its numbering restarted here; those releases were withdrawn.

### What Roj does

- One `/roj` skill: you state a need, and Roj offers a short list of your skills for it, offline and with no model call. `/roj verify-code` runs a named skill alone.
- Skills are registered at pinned commits with an untouched copy beside yours, so `roj update` merges upstream's changes into your edits. A repository you follow stays current.
- Playbooks, tools that run only the version you allowed, a memory per profile, your own notes, and Claude Duet through a Claude Code session.
- `/roj` can search your own wiki or Markdown files for a known fix before it works on a problem, and asks before it uses one.
  See [Your wiki, searched first](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/usage.md#your-wiki-searched-first) and [Your own documentation](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/usage.md#your-own-documentation).
  `roj wiki update` copies one Confluence space into a private repository of yours for it.
- `roj starter` registers nineteen skills; its review pick rests on [a comparison of two review skills](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/review-comparison.md).

### Install

- The pasted line in [Install](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/install.md) needs no Rust.
- With Rust, `cargo install roj && roj init` installs Roj from crates.io.
  See [With cargo](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/install.md#with-cargo), which also says how to switch without keeping two copies.

### If you installed a 1.x release

Run the install line again; `roj --version` then says 0.1.0.
Your registry and journal stay, and, as after any run of the line, `roj init` brings back starter skills you removed.
