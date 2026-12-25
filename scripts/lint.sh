#!/usr/bin/env bash
# The lint steps, kept in one list so the push hook and the quick check run the same ones.
set -euo pipefail
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
scripts/check-intent.sh
shellcheck scripts/*.sh .githooks/pre-push
