# roj - instructions for agents
Roj is a command-line companion that helps AI coding agents find, load and keep track of the skills they use.
It is written in Rust and calls no model itself.
## Layout
- `crates/roj`: the thin program: `main.rs`, `cli.rs`, and flags per command in `commands/<name>.rs`.
- `crates/roj-core`: every rule, one typed result per command, in `commands/<name>.rs`, with shared domain modules beside it in `src/`; it never prints.
- `crates/roj/tests/cli/`: end-to-end tests (one binary) that run the real program in a scratch `ROJ_HOME`.
- `voice/`: the `roj-voice` listener, its own Cargo workspace that links no roj crate; check it with `cd voice` and the same fmt, clippy, nextest and deny commands (`.github/workflows/voice.yml`).
- `docs/`: PRD, architecture, tech spec, flows and decision records. `scripts/`: gate helpers.
## Run and test
- Needs Rust (pinned in `rust-toolchain.toml`), `cargo-nextest`, `cargo-deny` and installed Git.
- Run: `cargo run -p roj -- list`.
- Tests: `cargo nextest run --workspace`.
- Quick check: `scripts/quick-check.sh`.
- TLA+ models of the design (needs Java; about two minutes): `scripts/check-models.sh`; see `docs/models/README.md`.
- GitHub cancelled the macOS job for lack of a runner: before merging, run `scripts/mac-check.sh <head commit>` on a Mac and post the status it prints.
- Release files and the install smoke test: `scripts/install-smoke.sh` (needs `dist` 0.34).
<!-- baseline:start v3 - kept current by baseline -->
## Working rules
- Find or create the issue first. Name the branch `<type>/<short-topic>`.
- Run `baseline gate`, then `git push origin <branch>`.
- Secrets live in Infisical. Never commit one or put one on a command line.
- No code file over 1,000 lines.
- Keep the README and documents current in the same pull request.
- Read VISION.md before judging what is worth building, once it exists.
- Write and fix tests by the test rules in `~/.baseline/rules/test-rules.md`.
<!-- baseline:end -->
## Project rules
None yet.
## Maintaining this file
Keep it for what almost every session here needs.
Do not repeat the code or the personal rule file.
Prefer pruning to adding.
