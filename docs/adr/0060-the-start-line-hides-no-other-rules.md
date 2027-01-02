# ADR-0060: The start line reaches Codex, Gemini CLI, OpenCode and Junie, and hides none of your rules

Status: written 2 January 2027; in effect since the change that wrote it merged.
It adds the four apps that [ADR-0059](0059-the-start-line-is-personal.md) left out; what that record decides for the other hosts stays.
[ADR-0061](0061-the-start-line-follows-a-moved-folder.md) adds the folders that a variable moved, which this record left out.

## Context

ADR-0059 took the line out of a project's `AGENTS.md`, so these four apps got none.
Each reads a file of the person's own, but a new file can hide one that is there ([#321](https://github.com/rojcarranza/roj/issues/321)).
What each app really reads was seen on 2 January 2027, by running it against a stand-in for its model that kept every request:

- **Codex 0.180.0** reads `~/.codex/AGENTS.md`, or `~/.codex/AGENTS.override.md` in its place while that file holds more than blanks.
- **Gemini CLI 0.74.1** reads `~/.gemini/GEMINI.md`, also when `context.fileName` in its settings names another file.
- **OpenCode 1.19.6** reads `~/.config/opencode/AGENTS.md`, and `~/.claude/CLAUDE.md` only while the first does not exist; an empty one hides it too.
  It also reads every file that `instructions` in its config names.
  Of `config.json`, `opencode.json` and `opencode.jsonc` in `~/.config/opencode`, a later one's list replaces an earlier one's.
- **Junie 26.9.7** reads `~/.junie/AGENTS.md` beside the project's file.

## Decision

| App | The line goes into |
|---|---|
| Codex | `~/.codex/AGENTS.md`, and `AGENTS.override.md` too when it holds text of yours |
| Gemini CLI | `~/.gemini/GEMINI.md` |
| OpenCode | `~/.config/opencode/roj.md`, which Roj adds to the `instructions` list that OpenCode uses |
| Junie | `~/.junie/AGENTS.md` |

- Roj never makes OpenCode's global `AGENTS.md`.
- Where Roj up to 0.2.1 wrote the line into `~/.claude/CLAUDE.md` and OpenCode has no global `AGENTS.md`, OpenCode reads it there, so `roj.md` is left out, and taken out again if it is there ([#325](https://github.com/rojcarranza/roj/issues/325)).
  With `OPENCODE_DISABLE_CLAUDE_CODE` or `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT` on, OpenCode does not read that file, so it gets `roj.md` ([#328](https://github.com/rojcarranza/roj/issues/328)).
- Only an app whose folder is there gets the line; Roj makes no folder for one that is not.
- `jsonc-parser` edits OpenCode's config, so your comments stay. A config on one line gets several.
- A file that Roj cannot write is named and left as it is, and the other apps still get the line.

## Alternatives considered

- OpenCode's `AGENTS.md` where there is one, and the list only where there is none: two ways to do one thing, and the line goes when that file does.
- A config in `~/.opencode`, which OpenCode 1.19.6 adds to the others: no page documents it.
- Moving an earlier line from `~/.claude/CLAUDE.md` to the places above: that file is often a read-only link, and a run that names only these four apps would change a file of Claude Code.
- Rewriting the config with `serde_json`, as for Claude Desktop: it drops comments, and OpenCode's config may hold them.

## Consequences

- An override that you make for Codex after turning the line on has no line until you run setup again.
- Google's Antigravity reads `~/.gemini/GEMINI.md` too, so it gets the line as well.
- While OpenCode reads the line in `~/.claude/CLAUDE.md`, it loses it when you make a global `AGENTS.md` or take the line out for Claude Code alone, until you run `roj setup --start-line` again.
- Roj sees OpenCode's two variables only in the shell that setup runs in.
  Run from a shell without them, setup takes `roj.md` out again where `~/.claude/CLAUDE.md` holds the line; `roj setup --remove-start-line` and then `--start-line` moves the line out of that file, and no variable matters any more.
- Where `CODEX_HOME`, `XDG_CONFIG_HOME` or `JUNIE_HOME` moves an app's folder, the app does not see the line.
- The line asks; the model decides. With a small local model (`gpt-oss:20b`), Junie read the skill first in one try with the line and not in one without it. Codex, Gemini CLI and OpenCode went straight to the work each time.
  What they do with the models people use them with is not tried.

## Traces to

PRD ADV-4; rule R8; ADR-0059.
