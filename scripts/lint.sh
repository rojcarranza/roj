#!/usr/bin/env bash
# The lint steps, kept in one list so the push hook and the quick check run the same ones.
set -euo pipefail
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
# The line above skips Windows-only code. The GNU target checks it without Microsoft's tools.
cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu --locked -- -D warnings
scripts/check-intent.sh
scripts/check-size.sh
scripts/check-held-tests.sh
shellcheck scripts/*.sh .githooks/pre-push
