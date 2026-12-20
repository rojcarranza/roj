# Install

Roj is one program with no runtime.
The installer puts it in `~/.local/bin` and adds that folder to the start-up files of `sh`, `bash`, `zsh` and `fish`, so a new Git Bash, bash, zsh or fish window finds `roj`.
The shell you ran it in does not change, and PowerShell and cmd do not read those files.

## The one command

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/rojcarranza/roj/releases/latest/download/roj-installer.sh | sh
roj --version
```

It needs `curl` and Git.
The installer picks the file for the system it runs on:

| Where you run it | File installed |
|---|---|
| macOS, Apple silicon or Intel | the macOS file |
| Linux, 64-bit x86 or Arm | the Linux file |
| WSL Ubuntu | the Linux file |
| Git Bash on Windows | the Windows file, a `tar.gz`, so nothing beyond Git Bash is needed |

## Using roj in the same shell

Right after the install, the shell you ran it in may still say `roj: command not found`.
Run this once in that shell, or open a new terminal window:

```sh
export PATH="$HOME/.local/bin:$PATH"
roj --version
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

```sh
roj starter     # nineteen skills, each at a pinned commit; say y to its three questions
roj setup       # write the /roj skill to the agent folders found here
roj doctor
```

`roj starter` asks for your yes before it registers `superpowers`, `anthropic` and `kun`, because they carry scripts or have no licence.
Where no terminal can ask, such as an agent's shell, it registers the other eight, exits 1 and names `roj starter --yes`, which registers the rest.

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
A source Roj already holds, such as one from `roj starter`, keeps its commit; the row says so.
Delete the old skill folder and the start rule yourself once `roj doctor` is clean.

## Uninstall

Delete the program (`~/.local/bin/roj`) and, to drop the registry, the config and data folders (`~/.config/roj` and `~/.local/share/roj` on Linux and macOS; `%APPDATA%/roj` and `%LOCALAPPDATA%/roj` on Windows).

Also remove the line the installer added to your start-up files, or every new shell prints "No such file or directory" for `env.sh`.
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
