#!/usr/bin/env bash
# The quick check: what the gate runs on every system, minus the install job.
set -euo pipefail
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo nextest run --workspace --locked
scripts/check-intent.sh
shellcheck scripts/*.sh .githooks/pre-push
cargo deny check
