# ADR-0059: The start line goes into a person's own files, never a project's

Status: written 31 December 2026; in effect since the change that wrote it merged.
It says where the line of [ADR-0031](0031-optional-start-line.md) goes; that it is optional and off by default stays.
[ADR-0060](0060-the-start-line-hides-no-other-rules.md) gives Codex, Gemini CLI, OpenCode and Junie their own files, which this record left out.
[ADR-0061](0061-the-start-line-follows-a-moved-folder.md) adds the folders that a variable moved, for those apps and for Copilot in JetBrains.
[ADR-0062](0062-the-skill-follows-a-moved-folder.md) does the same for Claude Code, Copilot and Gemini CLI, with the skill and the agent files.

## Context

Up to 0.2.1 the line went to `~/.claude/CLAUDE.md` for Claude Code, and to files of the project for Copilot and the hosts of the shared folder ([#302](https://github.com/rojcarranza/roj/issues/302)).

- A project's file reaches everyone who works on the project once it is committed, and the line had to be written again for each project.
- A dotfiles tool often links `~/.claude/CLAUDE.md` to a read-only copy.
  Setup then stopped halfway with "Permission denied".

Claude Code and Copilot each read files that are the person's own, in every project.

## Decision

| Host | File |
|---|---|
| Claude Code | `~/.claude/rules/roj.md` |
| Copilot in VS Code | `~/.copilot/copilot-instructions.md` |
| Copilot in JetBrains | `global-copilot-instructions.md`, in the plugin's own folder |

- No flag adds the line to a project's file.
- Codex, Gemini CLI, OpenCode and Junie get no line, and setup says so.
- A line that an earlier Roj wrote into `~/.claude/CLAUDE.md` counts as on, so Claude Code never reads it twice.
- `--remove-start-line` also takes out the lines an earlier Roj wrote, in that file and in the project it runs in.
- Where a file of the project still holds such a line beside one of the person's own, setup names it with the commands that take it out, and changes nothing in it ([#328](https://github.com/rojcarranza/roj/issues/328)).

## Alternatives considered

- `~/.claude/CLAUDE.md`, with an error before anything is written where it is read-only: a person whose dotfiles tool owns that file could not use the option.
- `~/.copilot/instructions/roj.instructions.md`, a file of Roj's own: such a file applies by a file pattern, and a question in an empty chat has no file to match.
- Taking an earlier line out of the project's file whenever `--start-line` runs there: that file may be committed, and others may count on the line.
- The personal files of the four other hosts: OpenCode stops reading `~/.claude/CLAUDE.md` once its own global `AGENTS.md` exists, so making that file could silence a person's rules, and none of the four was tried.

## Consequences

- One run sets the line for every project, and a project's files never show that a person uses Roj.
- A person of the four other hosts who used the line in a project keeps it there until they remove it, and cannot add it to another project with Roj.
- Copilot in VS Code reads the line twice in a Local session, where the line is there for Claude Code too.
  In the source of VS Code 1.151.1 such a session takes `~/.claude/CLAUDE.md` and every file of `~/.claude/rules` beside `~/.copilot/copilot-instructions.md`; this was read and not run.
  A Copilot session reads only the last one, seen with the Copilot agent 1.0.129 on 2 January 2027, so leaving the line out there would leave that session without it.
  Microsoft removes Local sessions by February 2027.
- Where `CLAUDE_CONFIG_DIR` or `COPILOT_HOME` moves an app's folder, the app does not see the line, as it does not see the skill and agent files that setup writes.

## Traces to

PRD ADV-4; ADR-0031.
