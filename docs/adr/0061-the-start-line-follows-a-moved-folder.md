# ADR-0061: The start line also goes where a variable moved an app's folder

Status: written 2 January 2027; in effect since the change that wrote it merged.
It adds to [ADR-0060](0060-the-start-line-hides-no-other-rules.md) and [ADR-0059](0059-the-start-line-is-personal.md), which name each app's usual folder; the files and the edits they decide stay.
[ADR-0062](0062-the-skill-follows-a-moved-folder.md) adds `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` and `GEMINI_CLI_HOME`, which this record left out.

## Context

Some apps let you move the folder that holds your own rules by setting a variable.
Setup looked only in the usual folder, so the app never saw the line ([#323](https://github.com/rojcarranza/roj/issues/323)).
Where each app then reads was seen on 2 January 2027, for the first three by running them on Linux against a stand-in for their model that kept every request:

| App | Variable | The folder it then reads |
|---|---|---|
| Codex 0.180.0 | `CODEX_HOME` | the one it names |
| Junie 26.9.7 | `JUNIE_HOME` | the one it names |
| OpenCode 1.19.6 | `XDG_CONFIG_HOME` | `opencode` in it |
| Copilot in JetBrains, plugin 1.23.1 | `XDG_CONFIG_HOME` | `github-copilot` in it, on every system and without the `intellij` of its usual folder |

The plugin was not run: its row is from its compiled code.
The first three still find the skills in `~/.agents/skills`, so the `/roj` that the line names is there.

## Decision

- Setup looks in the folder that the variable names and in the usual one, both to find the app and for the line.
  An app that was not started from your terminal may not have the variable, and an agent's shell can have one that yours does not.
- Two names of one folder, such as a link, count once.
- Only a full path counts. An app reads a relative one from where it starts, so it names another folder in each place.
- A moved folder inside the project you are in gets no line, because everyone who works on the project would get it. Setup names it in `start_line_skipped`.
  A project that is the moved folder itself is your app's own, so it gets the line.
- Each folder is judged by its own files. Where OpenCode reads an earlier line in `~/.claude/CLAUDE.md`, that leaves `roj.md` out of a folder only when that folder has no `AGENTS.md` and OpenCode is not told to skip Claude's files.
- OpenCode's config names Roj's file by its path. In a config copied from the other folder, Roj replaces that name with the file of its own folder, so the line is read once.

## Alternatives considered

- Only the folder that the variable names: an app started without the variable loses the line, and setup in an agent's shell misses the folder you use.
- Roj's file in the usual folder, named by OpenCode's config in both: removing the usual folder then takes the line away without a word.
- A Roj setting for each app's folder: you would say twice what the app's variable already says.

## Consequences

- Setup sees a moved folder only where the variable is set, and so does `--remove-start-line`.
- Copilot in JetBrains is one host with two places, so when it is found in either, both get the line.
- `GEMINI_CLI_HOME` stays out: Gemini CLI 0.74.1 then looks for skills below that folder too, so the line would name a `/roj` that it does not have.
- `CLAUDE_CONFIG_DIR` and `COPILOT_HOME` stay out for the same reason; ADR-0059 says what setup misses there.

## Traces to

PRD ADV-4; rule R8; ADR-0059; ADR-0060.
