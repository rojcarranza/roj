#!/usr/bin/env bash
# Re-runs TLC on the TLA+ models in docs/models, each in its fixed form.
# A spec that also checks a rule on every pull request lives in proofs/tla instead.
# A config named *.probe-*.cfg is a reachability probe: it must be VIOLATED, which shows the
# fixed model still reaches the order it names (otherwise a stuck model would pass vacuously).
# Usage: scripts/check-models.sh [--large] [name-filter]
#   (e.g. RojLedger, RegistryRace.fixed-CrashAdd)
# --large runs the configs in docs/models/large instead, which need more time and memory than
# the nightly run has.
# Needs Java 11+. The TLC jar is downloaded once and checked against a pinned hash;
# set TLA2TOOLS=/path/to/tla2tools.jar to use your own copy instead.
set -euo pipefail

# 1.7.4 is an old release that upstream no longer rebuilds; 1.8.0 is republished with each
# rolling build, so its hash changes.
version=1.7.4
sha256=936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
url=https://github.com/tlaplus/tlaplus/releases/download/v$version/tla2tools.jar

root=$(cd "$(dirname "$0")/.." && pwd)
models=$root/docs/models
configs=$models
if [[ ${1:-} == --large ]]; then
  configs=$models/large
  shift
fi
filter=${1:-}

command -v java >/dev/null || {
  echo "check-models: java not found" >&2; exit 2
}

jar=${TLA2TOOLS:-}
if [[ -z $jar ]]; then
  jar=${XDG_CACHE_HOME:-$HOME/.cache}/roj/tla2tools-$version.jar
  if [[ ! -f $jar ]]; then
    mkdir -p "$(dirname "$jar")"
    curl -fsSL -o "$jar.part" "$url"
    echo "$sha256  $jar.part" | sha256sum -c --quiet - ||
      {
        rm -f "$jar.part"
        echo "check-models: tla2tools.jar hash mismatch" >&2; exit 2
      }
    mv "$jar.part" "$jar"
  fi
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

failed=0 ran=0
for cfg in "$configs"/*.cfg; do
  name=$(basename "$cfg" .cfg)
  [[ -z $filter || $name == *"$filter"* ]] || continue
  spec=${name%%.*}
  ran=$((ran + 1))
  log=$work/$name.log
  module=$models/$spec.tla
  [[ -f $module ]] || module=$root/proofs/tla/$spec.tla
  # TLC writes a trace module beside the spec on a violation; keep it out of the repository.
  # TLC 1.7.4 looks for the config beside the spec, so both go there.
  cp "$module" "$cfg" "$work/"
  # -deadlock: the models end in terminal states on purpose.
  status=0
  java -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers auto -deadlock \
    -metadir "$work/states-$name" -config "$work/$name.cfg" "$work/$spec.tla" >"$log" 2>&1 || status=$?
  if [[ $name == *.probe-* ]]; then
    if grep -q 'is violated' "$log"; then
      printf 'ok    %-52s reached\n' "$name"
    else
      failed=$((failed + 1))
      printf 'FAIL  %s: the probe was not violated, so the fixed model no longer reaches it\n' "$name"
      sed 's/^/    /' "$log"
    fi
  elif [[ $status -eq 0 ]]; then
    printf 'ok    %-52s %s\n' "$name" "$(grep -E 'distinct states found' "$log" | tail -1 | sed -E 's/.* ([0-9]+) distinct.*/\1 states/')"
  else
    failed=$((failed + 1))
    printf 'FAIL  %s\n' "$name"
    sed 's/^/    /' "$log"
  fi
done

[[ $ran -gt 0 ]] || {
  echo "check-models: no model matches '$filter'" >&2; exit 2
}
echo "$((ran - failed)) of $ran models pass"
[[ $failed -eq 0 ]]
