#!/usr/bin/env bash
# The quick check: the plan and proof check, then the gate's checks, some of which GitHub runs only on Linux, without the package, install and oldest-Rust jobs.
set -euo pipefail
# First, because it takes seconds and a change it refuses has to be redone, checks and review too.
sh scripts/plan-first.sh guard origin/main
scripts/lint.sh
cargo nextest run --workspace --locked
# The README's example of the library; nextest runs no examples.
cargo test --doc -p roj-wiki --locked
cargo deny check
