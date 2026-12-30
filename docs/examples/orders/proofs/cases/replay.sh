#!/bin/sh
# Compiles the shipped sources with the replay, outside the project, and runs one rule.
set -e
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
javac -d "$out" src/shop/*.java proofs/cases/Replay.java
java -cp "$out" Replay "$1"
