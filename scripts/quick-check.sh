#!/usr/bin/env bash
# The quick check: the gate's checks, some of which GitHub runs only on Linux, without the install and oldest-Rust jobs.
set -euo pipefail
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo nextest run --workspace --locked
scripts/check-intent.sh
shellcheck scripts/*.sh .githooks/pre-push
cargo deny check
