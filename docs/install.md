# Install

Roj is one program with no runtime.
The one command below is the main way to install it; a computer with Rust can also [install it with cargo](#with-cargo).
The installer puts it in `~/.local/bin` and adds that folder to the start-up files of `sh`, `bash`, `zsh` and `fish`, so a new Git Bash, bash, zsh or fish window finds `roj`.
The shell you ran it in does not change, and PowerShell and cmd do not read those files.

## The one command

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/rojcarranza/roj/releases/latest/download/roj-installer.sh | sh && export PATH="$HOME/.local/bin:$PATH" && roj init
```

It needs `curl` and Git.
The line does three things in order: it installs Roj, puts `~/.local/bin` on the `PATH` of the shell you pasted it in, and runs `roj init`.
The installer has no step to run after it, so the line runs `roj init` itself; a program cannot change the `PATH` of the shell that started it, so the line's own `export` does that.
`roj init` registers the starter pack and Roj's own collection, writes the `/roj` skill, the crew file and the wiki helper for the hosts found, runs `roj doctor` and prints one summary that ends with what only you can do.

It shows the trust summaries of `superpowers`, `anthropic` and `kun` and asks once for all three.
To answer yes ahead of time, end the line with `roj init --yes`.
Where no terminal can ask, every answer is no unless `--yes` is there.
[Roj's own collection](https://github.com/rojcarranza/skills) needs no answer: installing Roj is the yes, and `roj init` prints its licence, scripts and size.
Its later changes, new and changed scripts included, come at the next `/roj` without asking; to get them only through `roj update`, run `roj add roj --no-follow` once, and later runs of `roj init` leave it so.
Removing the collection lasts only until the next `roj init`, which brings it back and follows it again.
If a collection cannot be fetched, for example with no network, `roj init` still sets up the rest, exits 1 and names `roj starter --yes`.
The installer picks the file for the system it runs on:

| Where you run it | File installed |
|---|---|
| macOS, Apple silicon or Intel | the macOS file |
| Linux, 64-bit x86 or Arm | the Linux file |
| WSL Ubuntu | the Linux file |
| Git Bash on Windows | the Windows file, a `tar.gz`, so nothing beyond Git Bash is needed |

## With cargo

A computer with Rust can build the latest release from [crates.io](https://crates.io/crates/roj):

```sh
cargo install roj && roj init
```

It needs Git and Rust 1.95 or newer, and downloads and compiles Roj and the libraries it uses.
On Windows outside WSL it also needs Microsoft's C++ build tools.
Elsewhere it needs the linker Rust already asks for, such as `build-essential` on Ubuntu or Xcode's command line tools on macOS.
cargo puts `roj` in `~/.cargo/bin`, or in `$CARGO_HOME/bin`; Rust's installer, `rustup`, adds that folder to your `PATH`, and if yours does not hold it, add it, or the shell will not find `roj`.

To update, run `cargo install roj && roj setup`: cargo builds only when there is a newer version, and `roj setup` refreshes Roj's own skill files.
`roj upgrade` leaves a copy that cargo built alone and prints that line.

### Switching between the two

The two ways put `roj` in different folders, so using both leaves two programs, and the order of your `PATH` decides which one runs.
Keep one.

From the one command to cargo, with no `roj` still running:

```sh
cargo install roj && ~/.cargo/bin/roj setup && rm ~/.local/bin/roj
```

Then open a new terminal window, or run `hash -r` in bash or zsh.
The old program goes only after cargo's copy has run `roj setup`, which rewrites the program's path that the `/roj` skill holds.
Your registry and journal stay as they are.
cargo's folder must be on your `PATH`, or the shell will not find `roj` once the old copy is gone; if you set `CARGO_HOME`, use its `bin` folder in the line.

From cargo back to the one command, remove cargo's copy first, then run [the one command](#the-one-command):

```sh
cargo uninstall roj
```

## Updating

```sh
roj upgrade
```

It needs `curl` and `tar`, which macOS, Windows and most Linux systems have.
It looks up the newest release and changes nothing when you have it.
Otherwise it downloads the file for your system, checks its SHA-256 against the one in the release, starts the new program once, puts it in place of the old one and runs its `roj setup`.
The SHA-256 comes from the same release as the file, so it catches a damaged download, not a release that someone else put out.
If anything fails before the new program is in place, the old one stays and still runs.
If only `roj setup` is left, because it failed or the upgrade was stopped there, run it yourself: a second `roj upgrade` finds nothing newer and changes nothing.

- **On Windows** a running program cannot be replaced, so the old one is first renamed to `roj-<version>.old` beside the new one; the next upgrade removes it.
  If the computer stops between that rename and the next, there is no `roj.exe`: rename that file back to `roj.exe`, or run [the one command](#the-one-command) again.
- **Roj 0.2.0 and older have no `roj upgrade`**: run [the one command](#the-one-command) again, which always updates too.
  It also runs `roj init`, which brings back starter skills you removed.
  On Windows, first close programs that keep Roj running, such as Claude Desktop or an editor, because Windows cannot replace a running program.

## Using roj in the same shell

The one line already did this for the shell you pasted it in.
If you ran only the installer, the shell may still say `roj: command not found`.
Run this once in that shell, or open a new terminal window:

```sh
export PATH="$HOME/.local/bin:$PATH"
roj init
```

In Git Bash, do not use the `source ...env.sh` line the installer prints at the end.
It shows a Windows path with backslashes, which Git Bash strips, so it fails with "No such file or directory".
The `export` line above, or a new Git Bash window, works.

## Git Bash or WSL Ubuntu

Install Roj where your editor runs.
A Windows editor opening a Windows folder uses Git Bash; an editor opened in WSL uses WSL Ubuntu.
The two are separate installs with separate stores, because a Windows-side editor does not read WSL's folders; `roj doctor` says which one is running.
Roj prints paths with forward slashes on Windows, so agents in Git Bash can use them.

## The first releases are unsigned

A program fetched with `curl` carries no download mark, so macOS and Linux run it without a prompt.
Windows may still ask you to confirm the first run of an unsigned file.

A company-managed Windows computer may refuse an unsigned file outright.
Roj cannot see your employer's policy, so this is only known by trying.
If it refuses, use WSL Ubuntu first: the Linux file runs there and needs no signature.
Signing the Windows file costs money and a certificate; building Roj on that computer with Rust's GNU toolchain is the other route.
Open an issue if you need Roj on the Windows side of a managed computer.

## First steps after installing

`roj init` is all of it, and it is safe to run again: it changes nothing that is already right and, after an update, refreshes the `/roj` skill, crew file and wiki helper Roj wrote.
It never replaces a file Roj did not write.
Its steps are also commands of their own:

```sh
roj starter     # the starter pack and Roj's own collection; say y to its three questions
roj setup       # write the /roj skill to the agent folders found here
roj doctor
```

`roj starter` asks for your yes before it registers `superpowers`, `anthropic` and `kun`, because they carry scripts or have no licence.
Where no terminal can ask, such as an agent's shell, it registers the other eleven and Roj's own collection, exits 1 and names `roj starter --yes`, which registers the rest.
`roj init` leaves out what is yours to do: the Claude Duet steps (see [docs/usage.md](usage.md#calling-roj-from-claude-duet)), the start line (`roj init --start-line`), the sign-in to a private memory repository, and each script's `roj tool allow`.

## Moving from the old tool

The old tool is the Go program in `rojcarranza/cali`.
Install Roj beside it, then:

```sh
roj import --from-old --dry-run   # what would register, at which commits
roj import --from-old             # register the same skills at the same commits
roj setup
roj doctor
```

`roj import` reads the old `cali.yaml` and `cali.lock` from the old tool's config folder and from the project, and registers each skill at the commit the lock pins.
It reports fields Roj has no use for (`targets`, `requires`, `load`), skills it cannot register with the reason (the old tool's own `cali` skill among them), the old `sources:` repositories each with the `roj add` that registers it, the old skill and any `using-superpowers` start rule it finds; it removes nothing.
If you moved an app's folder with `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` or `GEMINI_CLI_HOME`, run it with the same variable set, and it looks there too.
A source Roj already holds, such as one from `roj starter`, keeps its commit; the row says so.
Delete the old skill folder and the start rule yourself once `roj doctor` is clean.

## Uninstall

Delete the program (`~/.local/bin/roj`, on Windows `roj.exe` and any `roj-<version>.old` there, or `cargo uninstall roj` for a copy cargo built) and, to drop the registry, the config and data folders (`~/.config/roj` and `~/.local/share/roj` on Linux and macOS; `%APPDATA%/roj` and `%LOCALAPPDATA%/roj` on Windows).

`roj init` also wrote files that point at the program you are deleting: the `roj` skill, the `/roj-wiki` command and the `roj-crew` and `roj-wiki` agent files in the agent folders it found (`~/.claude/skills/roj`, `~/.claude/skills/roj-wiki`, `~/.claude/agents/roj-crew.md`, `~/.claude/agents/roj-wiki.md`, `~/.copilot/agents/roj-wiki.agent.md`, `~/.agents/skills/roj`), the `roj` entry in Claude Desktop's `claude_desktop_config.json` and, if you used `--start-line`, the sentence between the `roj:start-line` markers in your own instruction files (`~/.claude/rules/roj.md`, `~/.copilot/copilot-instructions.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md`, `~/.config/opencode/roj.md`, `~/.junie/AGENTS.md`) and the entry `~/.config/opencode/roj.md` in your OpenCode config.
If you moved an app's folder with a variable such as `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` or `GEMINI_CLI_HOME`, the same files are in the folder it names.
Delete each by hand; `roj setup --remove-start-line` takes out the sentence, and inside a project also the one that Roj 0.2.1 or older wrote there.

If you ever installed with the one command, also after switching to cargo, remove the line the installer added to your start-up files, or every new shell prints "No such file or directory" for `env.sh`.
The line ends in `/roj/env.sh"`, whatever folder it names.
It sits in `~/.profile`, `~/.bashrc`, `~/.bash_profile`, `~/.bash_login`, `~/.zshrc` and `~/.zshenv`, whichever of them exist; zsh reads the last two from `$ZDOTDIR` when you set it.
Delete that line by hand, or run this, which works on Linux, macOS and Git Bash:

```sh
for f in ~/.profile ~/.bashrc ~/.bash_profile ~/.bash_login "${ZDOTDIR:-$HOME}/.zshrc" "${ZDOTDIR:-$HOME}/.zshenv"; do
  [ -f "$f" ] && grep -v '/roj/env\.sh"$' "$f" > "$f.tmp" && cat "$f.tmp" > "$f"; rm -f "$f.tmp"
done
```

For fish, delete `~/.config/fish/conf.d/roj.env.fish`.
In Git Bash, `~` is your Windows home folder.

That line also put `~/.local/bin` on your `PATH`.
If other programs live in that folder, add `export PATH="$HOME/.local/bin:$PATH"` to the same file in its place.
