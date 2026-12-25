#!/usr/bin/env bash
# The quick check: the gate's checks, some of which GitHub runs only on Linux, without the install and oldest-Rust jobs.
set -euo pipefail
scripts/lint.sh
cargo nextest run --workspace --locked
cargo deny check
