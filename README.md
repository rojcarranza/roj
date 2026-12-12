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
roj list                 # every skill as source/skill, with its commit and state
roj load <source/skill>  # where the skill's files are, ready to read; the project's copy wins inside a project
roj remove superpowers/brainstorming
roj remove --undo        # put the last removal back, edits included
roj doctor               # what is wrong and the way out; --fix repairs what has one safe fix
roj outdated             # per source: commits behind, files changed, skills you edited
roj update               # bring upstream changes in and keep your edits
roj update --undo        # put the last update back
```

Skill names carry their source, so two collections with a skill of the same name register side by side.
Roj fetches with your installed Git at one pinned commit and keeps an untouched copy of each skill beside the copy you edit.
An update merges upstream's changes into your edited copy with Git's own merge; a conflict writes nothing, names the file and offers `--resolve mine` or `--resolve theirs`.
Add `--format json` for stable keys or `--agent` for compact lines; Roj prints paths with forward slashes on Windows.

## Files

- `roj.toml` is what you asked for, in the machine's config folder or in a project's root.
- `roj.lock` holds the exact commit and hash of each skill.
- The store (`~/.local/share/roj` on Linux and macOS, `%LOCALAPPDATA%/roj` on Windows) holds both copies of each skill.
- `ROJ_HOME` replaces both folders, which tests use for a scratch home.

## Status

This is the engine core and updates: `add`, `list`, `load`, `remove` with `--undo`, `doctor`, `outdated`, `update` with `--undo`, and `version`.
Routing, the journal and the `/roj` skill follow in later pieces; see [docs/](docs/tech-spec.md) for the plan.

## Build and test

```sh
scripts/quick-check.sh   # format, lints, tests, licences and advisories
```

The gate runs on macOS, Linux and Windows, and installs the release files with the one shell command in Git Bash on the Windows runner.
The Windows 11 virtual machine used for the shell tests is described in [docs/windows-vm.md](docs/windows-vm.md).
