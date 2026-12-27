# Version 0.1.0

The first numbered release of this line.
Roj released 1.0.0 to 1.3.0 before its numbering restarted here; those releases were withdrawn.

## What Roj does

- One `/roj` skill: you state a need, and Roj offers a short list of your skills for it, offline and with no model call. `/roj verify-code` runs a named skill alone.
- Skills are registered at pinned commits with an untouched copy beside yours, so `roj update` merges upstream's changes into your edits. A repository you follow stays current.
- Playbooks, tools that run only the version you allowed, a memory per profile, your own notes, and Claude Duet through a Claude Code session.
- `/roj` can search your own wiki or Markdown files for a known fix before it works on a problem, and asks before it uses one.
  See [Your wiki, searched first](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/usage.md#your-wiki-searched-first) and [Your own documentation](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/usage.md#your-own-documentation).
  `roj wiki update` copies one Confluence space into a private repository of yours for it.
- `roj starter` registers nineteen skills; its review pick rests on [a comparison of two review skills](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/review-comparison.md).

## Install

- The pasted line in [Install](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/install.md) needs no Rust.
- With Rust, `cargo install roj && roj init` installs Roj from crates.io.
  See [With cargo](https://github.com/rojcarranza/roj/blob/v0.1.0/docs/install.md#with-cargo), which also says how to switch without keeping two copies.

## If you installed a 1.x release

Run the install line again; `roj --version` then says 0.1.0.
Your registry and journal stay, and, as after any run of the line, `roj init` brings back starter skills you removed.
