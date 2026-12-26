#!/usr/bin/env bash
# The quick check: the gate's checks, some of which GitHub runs only on Linux, without the package, install and oldest-Rust jobs.
set -euo pipefail
scripts/lint.sh
cargo nextest run --workspace --locked
# The README's example of the library; nextest runs no examples.
cargo test --doc -p roj-wiki --locked
cargo deny check
