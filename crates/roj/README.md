# roj

Roj is a command-line companion that finds, loads and keeps track of the skills your AI coding agents use.

```text
$ roj route "fix the failing login test"
kind: bug  ask: chains
playbook: bug (3 steps)
  1 debug  superpowers/systematic-debugging
  2 tdd  superpowers/test-driven-development  crew
  3 verify  superpowers/verification-before-completion  gate: evidence
next: roj load superpowers/systematic-debugging
```

It offers one short list of skills per request, offline and with no model call.
It pins each skill at a commit, and brings upstream's changes in without losing your edits.

- [Install](https://github.com/rojcarranza/roj/blob/main/docs/install.md)
- [Usage](https://github.com/rojcarranza/roj/blob/main/docs/usage.md)
- [Source, design and issues](https://github.com/rojcarranza/roj)

## Licence

MIT
