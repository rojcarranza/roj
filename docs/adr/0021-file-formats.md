# ADR-0021: TOML for manifest, lock and playbooks; YAML read only for skill headers

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Files must be readable and editable by the user, kept in Git, and written safely by Roj.

## Decision

`toml` 1.2 and `toml_edit` 0.25 for the manifest, the lock and playbooks; `toml_edit` keeps comments. `serde-saphyr` 3.0 reads a skill’s YAML header (no unsafe code). Markdown for ledgers. No database. `serde_yaml` is deprecated and `serde_yml` has a security advisory.

## Alternatives considered

JSON or YAML for the manifest; a database.

## Consequences

Two parsers. The lock may move to JSON if TOML proves awkward.

## Traces to

Spec chapter 2; research of 10 December 2026.
