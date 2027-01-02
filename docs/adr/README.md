# Design records

One decision per record.
Each says what was decided, what else was considered and what it costs.
A later record can supersede an earlier one; status says so.
Records 0001 to 0034 were written on 11 December 2026 with the first documents; each later record carries its own date.
All take effect when they merge.

| Record | Decision |
|---|---|
| [ADR-0001](0001-name-and-language.md) | The name is Roj and the engine is written in Rust from nothing |
| [ADR-0002](0002-orchestrator-skill-over-engine.md) | One orchestrator skill over an engine that calls no model |
| [ADR-0003](0003-skills-loaded-by-path.md) | Skills are loaded by path from a store; hosts list only the Roj skill |
| [ADR-0004](0004-documents-before-code.md) | Documents first, then separate pieces, with a go signal between |
| [ADR-0005](0005-cli-output-clap.md) | One typed result per command; `clap` parses; three output formats |
| [ADR-0006](0006-source-qualified-names.md) | Skill names carry their source |
| [ADR-0007](0007-updates-keep-edits.md) | Updates merge three ways against an untouched copy; a conflict writes nothing |
| [ADR-0008](0008-one-skill-state.md) | One state per skill from one function and one table |
| [ADR-0009](0009-plan-step-and-run-states.md) | A plan step with the user’s yes, and named run states |
| [ADR-0010](0010-plan-review-on-a-page.md) | Plan review on a page uses a registered tool, not a built-in viewer |
| [ADR-0011](0011-checks-are-commands.md) | Tests, formatting and linting are commands, not skills |
| [ADR-0012](0012-git-and-ureq-for-fetching.md) | Fetch with the installed `git`; `ureq` for GitHub lookups |
| [ADR-0013](0013-routing-bm25.md) | Routing is a short, offline text ranking with history, never a forced pick |
| [ADR-0014](0014-profiles-and-journal.md) | One journal per profile, keyed by project and host |
| [ADR-0015](0015-memory-stores.md) | Three memory stores, chosen per profile: local, sync, project |
| [ADR-0016](0016-preferences-per-profile.md) | Preferences resolve in a fixed order, and a profile can carry its own |
| [ADR-0017](0017-tools-and-run.md) | Roj registers and runs tools, through three checks, and is not an MCP client |
| [ADR-0018](0018-advice-and-notes.md) | Ask Kun now; the user’s own four notes files later, in the root of the memory place |
| [ADR-0019](0019-infinitary-bridge.md) | The Infinitary bridge uses commands that already exist |
| [ADR-0020](0020-voice-designed-now-built-later.md) | Voice is a separate Mac listener in its own workspace (revised) |
| [ADR-0021](0021-file-formats.md) | TOML for manifest, lock and playbooks; YAML read only for skill headers |
| [ADR-0022](0022-journal-jsonl.md) | The journal is JSON Lines under the standard file lock |
| [ADR-0023](0023-mcp-mode-rmcp.md) | MCP mode uses `rmcp` and starts an async runtime only for `roj mcp` |
| [ADR-0024](0024-releases-dist-one-installer.md) | Releases with `dist`, five targets, one shell installer, unsigned first |
| [ADR-0025](0025-testing-and-gate.md) | Tests run the real program; every test names its intent; the gate has no AI step (revised) |
| [ADR-0026](0026-windows-specifics.md) | Windows: copy by default, forward slashes, plain paths |
| [ADR-0027](0027-errors-and-logging.md) | Failures are typed values; `thiserror`, `anyhow`, `tracing` |
| [ADR-0028](0028-rust-baseline.md) | Rust 1.100, edition 2024, minimum 1.95 |
| [ADR-0029](0029-test-computers.md) | Test on a Mac, a Linux computer and a Windows virtual machine |
| [ADR-0030](0030-independent-open-source.md) | Roj is open source and independent of anyone’s setup |
| [ADR-0031](0031-optional-start-line.md) | The start line is optional and off by default |
| [ADR-0032](0032-hosts-first-set.md) | Hosts are entries; the first set is documented, the rest are untested |
| [ADR-0033](0033-starter-pack.md) | A starter pack of twenty skills, one per job, the four that those call, and Roj's own collection |
| [ADR-0034](0034-engine-core-dependencies.md) | The engine core keeps its dependencies few |
| [ADR-0035](0035-merge-with-git-merge-file.md) | Updates merge with the installed `git merge-file` |
| [ADR-0036](0036-strict-lints.md) | Strict lints are set once for the workspace; only the program prints |
| [ADR-0037](0037-registry-lock-and-intent.md) | One lock for the registry, and an intent record a killed command leaves for the next |
| [ADR-0038](0038-adopt-a-folder.md) | Adopting a folder records it against the nearest stored copy |
| [ADR-0039](0039-claude-duet-through-a-session.md) | Claude Duet reaches Roj through a Claude Code session, not a public address |
| [ADR-0040](0040-one-line-install.md) | One pasted line installs Roj, puts it on the path and runs `roj init` |
| [ADR-0041](0041-text-view-beside-agent-lines.md) | A designed text view for people, beside unchanged agent lines and JSON |
| [ADR-0042](0042-voice-listener-libraries.md) | The voice listener uses cpal, sherpa-onnx, `say` and the user's own Claude Code |
| [ADR-0043](0043-speech-model-from-a-fixed-commit.md) | The listener's speech-to-text model comes from a fixed Hugging Face commit, not a sherpa-onnx release file |
| [ADR-0044](0044-flushed-saves.md) | Saves are flushed to disk, so a power cut leaves no file empty |
| [ADR-0045](0045-follow-and-run-named-skills.md) | A followed source stays current, Roj's own collection among them, and a named skill is the whole plan |
| [ADR-0046](0046-a-known-fix-first.md) | A problem is looked up on the person's own wiki first, live and with a yes |
| [ADR-0047](0047-own-documentation-by-section.md) | A person's own documentation is searched by section, on their computer |
| [ADR-0048](0048-search-lines-written-by-the-users-ai.md) | Each page of a wiki gets a search line, written by the AI the person already uses |
| [ADR-0049](0049-a-private-copy-of-a-space.md) | One Confluence space is copied into a private repository of the person's, when they ask |
| [ADR-0050](0050-a-named-wiki-or-run-picks-the-profile.md) | A named wiki or run picks the profile when nothing sets one |
| [ADR-0051](0051-a-small-model-looks-up-the-wiki.md) | A small model looks up the person's own wiki |
| [ADR-0052](0052-load-prints-the-skills-text.md) | `roj load` prints the skill's text, so an agent opens no file to follow it |
| [ADR-0053](0053-the-path-fits-the-size-of-the-job.md) | The path fits the size of the job, and rarely used instructions sit in files of their own |
| [ADR-0054](0054-a-request-names-the-wiki-to-search.md) | A request that names a wiki searches that one, and other wikis' pages come apart |
| [ADR-0055](0055-roj-upgrades-itself.md) | `roj upgrade` puts the newest release in place of the installed one, only when the person runs it |
| [ADR-0056](0056-jira-tickets-by-two-reads.md) | Jira tickets are read through two commands that can only read |
| [ADR-0057](0057-comments-received-are-a-kind-of-their-own.md) | Comments received in a review are a kind of their own, `feedback`, which the agent names |
| [ADR-0058](0058-a-stand-in-is-said.md) | A step or a named collection without its own skill says so, with the command that adds it |
| [ADR-0059](0059-the-start-line-is-personal.md) | The start line goes into a person's own files, never a project's |
| [ADR-0060](0060-the-start-line-hides-no-other-rules.md) | The start line reaches Codex, Gemini CLI, OpenCode and Junie, and hides none of your rules |
| [ADR-0061](0061-the-start-line-follows-a-moved-folder.md) | The start line also goes where `CODEX_HOME`, `JUNIE_HOME` or `XDG_CONFIG_HOME` moved an app's folder |
| [ADR-0062](0062-the-skill-follows-a-moved-folder.md) | The skill, the agent files and the start line go where `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` or `GEMINI_CLI_HOME` moved an app |

The Rust picks are ADR-0005 (command line), 0007 and 0035 (merge), 0012 (fetching), 0013 (routing), 0021 (file formats), 0022 (journal), 0023 (MCP), 0024 (releases), 0025 (tests and gate), 0026 (Windows), 0027 (errors and logging), 0028 (language baseline), 0036 (lints) and 0042 (voice listener).

The research behind them was read on 10 December 2026 from each crate's registry page and repository; no measurement was run and nothing was built.
ADR-0020 (revised) and ADR-0042 were written when the voice listener was built and measured.
