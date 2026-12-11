# ADR-0026: Windows: copy by default, forward slashes, plain paths

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Symlink creation is a privileged action on Windows; links may not survive antivirus or sync tools; agents in Git Bash take forward slashes.

## Decision

Roj copies skills by default; `junction` 2.1 gives links where wanted. `dunce` canonicalises paths without the extended prefix; `etcetera` finds the config and data folders.
Roj prints every path with forward slashes.
Whether each host follows a link is untested, so copies are the default.

## Alternatives considered

Symlinks by default.

## Consequences

More disk use.

## Traces to

Spec chapters 1 and 7; research of 10 December 2026.
