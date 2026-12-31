# roj

Roj is a command-line companion that finds, loads and keeps track of the skills your AI coding agents use.

```text
$ roj route "fix the failing login test"
kind: bug  ask: chains
playbook: bug (4 steps)
  1 debug  superpowers/systematic-debugging
  2 tdd  superpowers/test-driven-development  crew
  3 simplify  ponytail/ponytail
  4 verify  superpowers/verification-before-completion  gate: evidence
next: small job in this project (at most two source files and their tests, nothing sent outside): go on without asking, roj load superpowers/test-driven-development ponytail/ponytail --kind bug --mode direct; larger: plan the playbook
```

It offers one short list of skills per request, offline and with no model call.
It pins each skill at a commit, and brings upstream's changes in without losing your edits.

## Install

With Rust 1.95 or newer and Git:

```sh
cargo install roj && roj init
```

On Windows outside WSL, the build also needs Microsoft's C++ build tools.
To update, run `cargo install roj && roj setup`.
Without Rust, or to switch from a copy the pasted install line put in `~/.local/bin`, see [Install](https://github.com/rojcarranza/roj/blob/main/docs/install.md).

## Read more

- [Install](https://github.com/rojcarranza/roj/blob/main/docs/install.md)
- [Usage](https://github.com/rojcarranza/roj/blob/main/docs/usage.md)
- [Source, design and issues](https://github.com/rojcarranza/roj)

## Licence

MIT
