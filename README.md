# roj

Roj is a command-line companion that helps AI coding agents find, load and keep track of the skills they use.
It is written in Rust and calls no model itself.

## Install

One shell command installs the right file for your system.
It works on macOS, Linux, in Git Bash on Windows (the Windows file) and in WSL Ubuntu (the Linux file).

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/rojcarranza/roj/releases/latest/download/roj-installer.sh | sh
```

It needs `curl` and Git; the Windows file is a `tar.gz`, so Git Bash needs nothing extra.
The first releases are unsigned.
Install Roj where your editor runs: Git Bash for Windows projects, WSL Ubuntu for projects opened in WSL.

## Use

```sh
roj add superpowers      # register a collection by its short name, or owner/repo, a Git address or a folder
roj try matt/grill-me    # fetch one skill to use once; nothing is registered
roj search "test first"  # registered skills by text; --known adds the built-in collections and tools
roj show superpowers/test-driven-development   # source, commit, licence, scripts, job and what names it
roj list                 # every skill as source/skill, with its commit and state; --tools adds tools
roj load <source/skill>  # where the skill's files are, ready to read; the project's copy wins inside a project
roj remove superpowers/brainstorming
roj remove --undo        # put the last removal back, edits included
roj doctor               # what is wrong and the way out; --fix repairs what has one safe fix
roj outdated             # per source: commits behind, files changed, skills you edited
roj update               # bring upstream changes in and keep your edits
roj update --undo        # put the last update back
roj add --prefer tdd=superpowers/test-driven-development   # which skill does a job two skills can do
roj tool add chrome-devtools-axi --use "drive a browser: open a page, click, fill a form"
roj tool list            # each tool, found or missing; roj tool allow <name> allows one script version
roj run [--run <id>] <tool> [args]    # start a registered tool: output and exit code pass through, the call is recorded
roj setup                # write the skill to the folders the hosts here read, or the MCP entry for a host with no terminal
roj mcp                  # serve route, load, done and run over MCP, for a host that has no terminal
```

The short names are `superpowers`, `addy`, `matt`, `kun`, `ponytail`, `anthropic` and `awesome-copilot`.

Skill names carry their source, so two collections with a skill of the same name register side by side.
Roj fetches with your installed Git at one pinned commit and keeps an untouched copy of each skill beside the copy you edit.
An update merges upstream's changes into your edited copy with Git's own merge; a conflict writes nothing, names the file and offers `--resolve mine` or `--resolve theirs`.
When a new skill can do a job another registered skill already does, `roj add` names the overlap and asks which to prefer; `roj doctor` lists any job still without a preference.
`roj remove` stops and names the file when a preference or a playbook names the skill, unless `--force`.

A tool is a program on your path or a script a collection brings in `tools/<name>.toml`.
Roj never installs a program, and adding or updating a collection runs none of its scripts.
A script is stored at the collection's commit; `roj tool allow` allows that one version, and a changed script loses its allow until you read it and allow it again.
`roj run [--run <id>] <tool> [arguments]` (Roj's flags go before the tool; everything after it is the tool's) refuses a name that is not registered, a script not allowed at this version, and a tool that acts outside the machine when the run's plan has no yes, and names the next step each time.
Otherwise it starts the tool with your arguments as given and no shell, passes its output and exit code through unchanged, saves a capped copy of the output in the run ledger and counts the tool once in the journal.
A program an agent starts itself still works but is not recorded; the host's own permission prompt stays the real stop.
`roj mcp` is a server for hosts without a terminal, such as Claude Desktop's chat tab; it refuses a tool that acts outside the machine, because no yes can be recorded there.
Roj is not an MCP client and connects to no MCP server.
Add `--format json` for stable keys or `--agent` for compact lines; Roj prints paths with forward slashes on Windows.

## Files

- `roj.toml` is what you asked for, in the machine's config folder or in a project's root.
- `roj.lock` holds the exact commit and hash of each skill and each collection tool.
- `allow.toml` in the data folder holds each allowed script version.
- The store (`~/.local/share/roj` on Linux and macOS, `%LOCALAPPDATA%/roj` on Windows) holds both copies of each skill.
- `ROJ_HOME` replaces both folders, which tests use for a scratch home.

## Status

This is the engine core, updates, lookup, routing and the journal: `add` with `--prefer`, `try`, `search`, `show`, `list`, `route`, `load`, `done`, `history`, `stats`, `forget`, `sync`, `setup`, `remove` with `--undo` and `--unused`, `doctor`, `outdated`, `update` with `--undo`, `tool` and `version`.
`roj route "<need>"` ranks your registered skills offline, with no model, and lifts the ones you used and finished here.
Each profile (work, personal, ...) keeps its own journal: on this machine only, in a private Git repository you name (`roj setup --profile personal --memory sync --remote github.com/you/roj-memory`), or in the project.
`roj route` also returns the matching playbook of the five that ship (idea, feature, bug, refactor, review).
The `/roj` skill, run ledgers (`roj ledger`), `roj check`, the Infinitary handoff (`roj handoff`) and host setup (`roj setup` writes the skill to the fewest folders the hosts it finds read, adds the MCP entry for Claude Desktop's chat tab, and writes the crew agent file for Claude Code), `roj run` and `roj mcp` are in too; see [docs/](docs/tech-spec.md) for the plan.

## Build and test

```sh
scripts/quick-check.sh   # format, lints, tests, licences and advisories
```

The gate runs on macOS, Linux and Windows, and installs the release files with the one shell command in Git Bash on the Windows runner.
The Windows 11 virtual machine used for the shell tests is described in [docs/windows-vm.md](docs/windows-vm.md).
