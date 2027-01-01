#!/usr/bin/env bash
# The quick check: the plan and proof check, the part of dod that runs no test, then the gate's checks, some of which GitHub runs only on Linux, without the package, install and oldest-Rust jobs.
set -euo pipefail
# First, because it takes seconds and a change it refuses has to be redone, checks and review too.
sh scripts/plan-first.sh guard origin/main
# Left to itself, mise would install a missing tool here; dod names it instead and refuses.
MISE_EXEC_AUTO_INSTALL=false mise exec -- dod check --static || {
  echo "quick-check: stopped at dod. Missing tools come with: mise install" >&2
  echo "quick-check: A dod that is too old is renewed with: mise upgrade github:rojcarranza/dod" >&2
  exit 1
}
scripts/lint.sh
# The tests save very often, and each save waits until the disk holds it. In memory they take about
# a third of the time; GitHub's runs still use a disk.
if [ "$(uname -s)" = Linux ]; then
  memory=$(mktemp -d /dev/shm/roj-tests.XXXXXX)
  trap 'rm -rf "$memory"' EXIT
  trap 'exit 130' INT TERM HUP
  export TMPDIR=$memory
fi
cargo nextest run --workspace --locked
# The README's example of the library; nextest runs no examples.
cargo test --doc -p roj-wiki --locked
cargo deny check
