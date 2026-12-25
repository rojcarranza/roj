#!/usr/bin/env bash
# The steps of the gate's macOS job, kept here so GitHub's runner and
# scripts/mac-check.sh on another Mac run the same ones. Needs cargo, cargo-nextest
# and dist on PATH.
set -uo pipefail
status=0

# Chained with && because `set -e` is ignored in anything followed by ||.
cargo fmt --all --check &&
  cargo clippy --workspace --all-targets --locked -- -D warnings &&
  cargo nextest run --workspace --locked &&
  scripts/check-intent.sh ||
  status=1

# Runs even after a failed step above, so every run reports the install result.
scripts/install-smoke.sh || status=1

exit "$status"
