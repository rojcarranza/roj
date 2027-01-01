# roj

Roj is a command-line companion that finds, loads and keeps track of the skills your AI coding agents use.

```text
$ roj route "fix the failing login test"
kind: bug  ask: chains
playbook: bug (4 steps)
  1 debug  superpowers/systematic-debugging
  2 tdd  superpowers/test-driven-development
  3 simplify  ponytail/ponytail
  4 verify  superpowers/verification-before-completion  gate: evidence
next: small job in this project (at most two source files and their tests, nothing sent outside): go on without asking, roj load superpowers/test-driven-development ponytail/ponytail --kind bug --mode direct; larger: plan the playbook
```

Skills pile up across collections, machines and projects, so agents load too many, load near-duplicates, or lose your edits when a collection updates.
Roj keeps one registry of them and one short list per request.

- **One short list.** `roj route` offers at most five skills for a need, offline, with no model call, and one `/roj` skill is all the agent lists.
- **Your skills by name.** `/roj verify-code` runs that skill alone, and a repository you follow (`roj add <source> --follow`) stays current as `/roj` routes, scripts included.
- **Your edits survive.**
  Each skill is pinned at a commit, an untouched copy sits beside yours, and `roj update` merges upstream's changes into your edited copy.
- **No name clashes.**
  Names carry their source, so two collections with a `test-driven-development` register side by side.
- **Your work wiki first.** Name a search tool, and `/roj` looks for a known fix on your Confluence wiki before it debugs, asking first ([how](docs/usage.md#your-wiki-searched-first)).
- **A Jira ticket as the input.** `/roj sb PROJ-1234` reads the ticket through jira-cli and hands it to that skill, and `/roj` can list what is assigned to you this sprint; it asks first and can only read ([how](docs/usage.md#your-jira-tickets)).
- **Your own pages, by section.** Name a folder of Markdown files, and `/roj` finds the section that fits a problem, on your computer, and asks before it uses the fix ([how](docs/usage.md#your-own-documentation)).
  Your AI can give each page the words people type for it, so it is found more often.
- **A private copy of your Confluence space.** `roj wiki update` keeps one space in a private repository of yours, without restricted pages, their authors' names or any page in which `gitleaks` finds a secret, and `/roj` searches it before the live wiki ([how](docs/usage.md#a-copy-of-your-confluence-space)).
- **A memory per profile.**
  Work and personal keep separate journals of what you used and how it ended.
- **Skills to start with.** Installing Roj brings twenty skills, one per job, and the four that those call, each at a pinned commit, and all of [Roj's own skills](https://github.com/rojcarranza/skills), which stay current.

## Install

Needs `curl` and Git, on macOS, Linux, Git Bash on Windows or WSL Ubuntu.

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/rojcarranza/roj/releases/latest/download/roj-installer.sh | sh && export PATH="$HOME/.local/bin:$PATH" && roj init
```

That one line installs Roj, puts it on the `PATH` of the shell you pasted it in, and runs `roj init`, which sets the computer up: it registers the starter skills, writes the `/roj` skill, the crew file and the wiki helper for the agents found here, runs `roj doctor` and prints what is left for you.
`roj init` shows the trust summaries of `superpowers`, `anthropic` and `kun`, which carry scripts or have no licence, and asks one question for the three.
It asks nothing for [Roj's own collection](https://github.com/rojcarranza/skills): it prints its licence, scripts and size, and follows it.
Each `/roj` then takes that collection's later changes, new and changed scripts included, without asking; `roj add roj --no-follow` ends that.
Add `--yes` to the end of the line to answer yes ahead of time.
Where no terminal can ask, such as an agent's shell, every answer is no unless `--yes` is there; Roj's own collection comes either way.
In Git Bash, ignore the `source` line the installer prints.

With Rust 1.95 or newer, this shorter line builds the latest release from [crates.io](https://crates.io/crates/roj) instead:

```sh
cargo install roj && roj init
```

On Windows outside WSL it also needs Microsoft's C++ build tools.
If you already installed with the line above, [switch](docs/install.md#switching-between-the-two) so that only one copy stays.

WSL versus Git Bash, switching and the unsigned Windows file: [docs/install.md](docs/install.md).

## Updating

```sh
roj upgrade
```

It puts the newest release in place and refreshes Roj's own skill files.
Roj 0.2.0 and older have no `roj upgrade`: run [the install line](#install) once more.
On Windows, first close programs that keep Roj running, such as Claude Desktop or an editor.
If cargo built your copy, of any version, run `cargo install roj && roj setup` instead.

More: [Updating](docs/install.md#updating).

## Quick start

`roj init` is safe to run again.
It never replaces a file Roj did not write.
The three steps it runs are also commands of their own: `roj starter`, `roj setup` and `roj doctor`.

Then type `/roj` in your agent and say what you want done.
To see it work first, [check a small example project with verify-code](docs/usage.md#example-check-a-small-project-with-verify-code): one message, and the verdicts you should get.
Coming from the old tool?
Run `roj import --from-old`.
Claude Duet can call Roj too, through a Claude Code session on your computer: add the `rojcarranza/roj` plugin marketplace on claude.ai once (it holds `call-roj`), then see [Calling Roj from Claude Duet](docs/usage.md#calling-roj-from-claude-duet).

## Use a copy of your Confluence space

Roj keeps the text of one space in a private Git repository of yours and on your computer, and `/roj` searches it there, without sending your problem to the wiki.
Where an employer owns the wiki, ask them first: its text goes into that repository, and a page that is opened reaches the AI model behind your agent.

You need:

- [confluence-cli](https://github.com/pchuri/confluence-cli) (Node 20 or newer), signed in to your wiki and registered with Roj:

  ```sh
  npm install -g confluence-cli
  confluence init --read-only
  roj tool add confluence --use "Search and read our Confluence wiki" --install "npm install -g confluence-cli" --outside
  ```

- [gitleaks](https://github.com/gitleaks/gitleaks); without it nothing is copied.
- An empty, private repository for the copy alone, without a first file, that lets you rewrite the history of `main`.
  Run `git ls-remote <its address>` once, so that Git has its sign-in.

Then name the space by its key, the short word after `/spaces/` or `/display/` in a page's address, and copy it:

```sh
roj wiki add team --space OPS --repo https://bitbucket.org/you/wiki-copy.git --tool confluence --profile work
roj wiki update team --profile work
```

Now type `/roj` and the problem, such as `/roj the login answers 401 after a password reset`.
`/roj` looks through the copy before the live wiki, tells you which page fits and asks before it uses the fix.
To only ask what the wiki says, type `/roj check the wiki: how do I reset a password?`: a small model looks it up and answers with the page's link ([how](docs/usage.md#ask-your-wiki-a-question)).
In Claude Code, `/roj-wiki how do I reset a password?` asks that small model directly, so your own menu shows two commands.
Only the profile you named sees the copy, so run your agent in that profile (`ROJ_PROFILE=work`, or `profile = "work"` in the project's `roj.toml`), or leave out `--profile` in the commands above.
Run `roj wiki update` again to bring the copy up to date; after 7 days `/roj` offers it, and after 45 it stops using an old copy.

What is left out, the other settings and a public wiki to try it on: [A copy of your Confluence space](docs/usage.md#a-copy-of-your-confluence-space).

## Usage

```sh
roj add <source>              # register a collection by short name, owner/repo, Git address or folder
roj try <source>/<skill>      # fetch one skill to use once; nothing is registered
roj search "test first"       # registered skills by text; --known adds the built-in collections
roj list                      # every skill as source/skill, with commit and state
roj load <source/skill>       # where the skill's files are, and its text to follow
roj update                    # bring upstream changes in and keep your edits; --undo reverts
roj remove <source/skill>     # remove a skill; --undo puts it back
roj outdated                  # per source: commits behind and skills you edited
roj tool add <name> --use ... # register a program for agents to run with roj run
roj ticket read <KEY> --run <id>   # one Jira ticket for the next skill; roj ticket sprint lists yours
roj wiki add <name> --folder <folder>   # search your own Markdown files, offline
roj wiki update               # copy the Confluence space you named into your private repository
roj doctor                    # what is wrong and the way out; --fix repairs the safe cases
```

Add `--format json` for stable keys or `--agent` for compact lines.
Every command: [docs/usage.md](docs/usage.md).

## Documentation

- [Install](docs/install.md) - which file, which shell, and what to do when Windows refuses it.
- [Usage](docs/usage.md) - what each command does, the files Roj keeps and how tools run.
- [How it works](docs/ARCHITECTURE.md) - design and limits; [tech spec](docs/tech-spec.md) and [PRD](docs/PRD.md).
- [TLA+ models](docs/models/README.md) - checked step orders for sync, registry, ledger and more; rerun with `scripts/check-models.sh`.
- [Voice listener](docs/voice.md) - `roj-voice`, a hands-free listener for the Mac; a separate program.
- [Design records](docs/adr/README.md) - why each choice was made; [review skills compared](docs/review-comparison.md).

## Contributing

Run `scripts/quick-check.sh` for the plan and proof check, the part of dod that runs no test, format, lints (also for Windows), shell scripts, tests, licences and advisories; it needs Rust, `cargo-nextest`, `cargo-deny`, `shellcheck`, [mise](https://mise.jdx.dev) with the tools `mise install` adds, [dod](https://github.com/rojcarranza/dod#install) and, on Linux, `jq` and the ALSA headers.
Turn on the push hook in a clone with `git config core.hooksPath .githooks`; it then also refuses a push while the format, Clippy, intent or `shellcheck` step fails.
The voice listener is a separate workspace: `cd voice` and run the same four Rust checks (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked`, `cargo deny check`); `.github/workflows/voice.yml` runs them on an Intel Mac.
The gate runs on Linux and Windows for a pull request, and also on an Intel Mac for every push to `main`.
[dod](https://github.com/rojcarranza/dod) also judges each pull request on Linux, by the standard in [AGENTS.md](AGENTS.md), and GitHub requires its check `gate`; `mise run setup && mise exec -- dod check` runs the same on your computer once [dod is installed](https://github.com/rojcarranza/dod#install).
A pull request that touches only files listed in `scripts/linux-only-change.sh`, such as this README and most documents, runs its tests on Linux alone and needs no Mac check; its two Windows jobs start, see that and stop.
A newer push to a pull request cancels the gate, dod and voice runs of the version it replaces.
On those Linux and Windows runners a test fails after two minutes unless `.config/nextest.toml` gives it longer.
GitHub often has no Apple silicon Mac to give, so before any other merge run `scripts/mac-check.sh <head commit>` on your own Mac; GitHub requires its status.
It runs the job's steps on the commit merged into `main`, installs nothing, and prints the commit status that records the result; post it with the line it prints.
It builds and tests on 4 processors, so the Mac keeps room for other work; `MAC_CHECK_PROCESSORS=<number>` before the command gives it another number.
The commit must be on a branch of this project on GitHub, whatever your clone calls `origin`: its code runs under your account without a sandbox, so a fork's commit is refused.
The Mac needs Rust and `cargo-nextest`, found in `$CARGO_HOME/bin` or else on your `PATH`, and `curl` fetches `dist` into a temporary folder when it is missing.
The Windows test machine is described in [docs/windows-vm.md](docs/windows-vm.md).

## License

MIT.
See [LICENSE](LICENSE).
