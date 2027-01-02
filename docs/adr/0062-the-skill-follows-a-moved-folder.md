# ADR-0062: The skill, the agent files and the start line go where a variable moved Claude Code, Copilot or Gemini CLI

Status: written 2 January 2027; in effect since the change that wrote it merged.
It adds the three variables that [ADR-0061](0061-the-start-line-follows-a-moved-folder.md) left out; what that record decides for the others stays.

## Context

ADR-0061 takes the start line to a moved folder only for apps that still find the skill in `~/.agents/skills`.
Three apps look nowhere else once their variable is set, so the line would name a `/roj` that they do not have ([#327](https://github.com/rojcarranza/roj/issues/327)).
What each reads was seen on 2 January 2027 on Linux, by running it against a stand-in for its model that kept every request:

| App | Variable | Skills it then reads | Its own instructions | Its agent files |
|---|---|---|---|---|
| Claude Code 2.1.358 | `CLAUDE_CONFIG_DIR` | `skills` in the folder it names | `CLAUDE.md` and `rules` there | `agents` there |
| Copilot CLI 1.0.129 | `COPILOT_HOME` | `skills` there, and no longer `~/.agents/skills` | `copilot-instructions.md` there | `agents` there |
| Gemini CLI 0.74.1 | `GEMINI_CLI_HOME` | `.agents/skills` and `.gemini/skills` there | `.gemini/GEMINI.md` there | none from Roj |

- None of them reads its usual folder then.
- A link counts for Copilot CLI by its name: with `COPILOT_HOME` naming a link to `~/.copilot` it reads no `~/.agents/skills`, and with `~/.copilot` itself it does.
- Gemini CLI finds the rules but not the skill where only `.gemini` in the folder is a link to the usual one.
- Two skills of one name in two folders are listed once by Copilot CLI.
- VS Code 1.151 takes `COPILOT_HOME` for Copilot's folder too; that is from its compiled code.

## Decision

- Where one of the three variables is set to a full path, setup writes the skill, the agent files and the start line where the app then reads them, and makes the folder if it is not there yet.
- The usual folder gets its files too while the app, or another app of the same host, has a folder in its usual place, or when you name the host.
  Where only the moved folder is there, setup makes no new one in the usual place.
- `~/.agents/skills` is always written for a host that reads it, because other apps read it as well.
- Whether the skill is there already is asked of the skills folder itself, not of the app's folder, because of the two kinds of links above.
- A moved folder inside the project you are in gets no file. The skill holds the path of Roj on your computer, and everyone who works on the project would get it. Setup lists it as `left-out`.
  A project that is the moved folder itself is your app's own, as in ADR-0061, so it gets them.
- A line that Roj up to 0.2.1 wrote into `CLAUDE.md` counts as on in the folder that holds it, so a copied folder is not given a second one.

## Alternatives considered

- Links from the moved folder to the usual one: Windows needs a right for them that many people do not have, and removing the usual folder would take the skill away.
- The line alone: it asks for a `/roj` that the app does not know.
- `skills` in `.gemini` for Gemini CLI: it works too, but the shared folder is the one Roj uses for it everywhere else.

## Consequences

- Setup, doctor and `--remove-start-line` see a moved folder only where its variable is set. After an upgrade, run `roj setup` once more in such a terminal to renew the files there.
- An agent's shell passes its app's variable on, so setup run there also writes to the folder that this app was given.
- A file in a moved folder that Roj did not write stops setup, as it does in the usual folder.
- A host can have two rows in the result of setup, one for each place.
- Not tried: the three apps on macOS and Windows, and Copilot in JetBrains with `COPILOT_HOME`.

## Traces to

PRD HST-1, ADV-2 and ADV-4; rule R8; ADR-0059; ADR-0061.
