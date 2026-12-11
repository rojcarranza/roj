# ADR-0028: Rust 1.100, edition 2024, minimum 1.95

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Users install a binary, so the minimum version protects only contributors and packagers.

## Decision

Rust 1.100 and edition 2024 pinned in `rust-toolchain.toml`; `rust-version = "1.95"`, checked by one job; release profile with thin LTO, one codegen unit, stripped, `panic = "abort"`; `Swatinem/rust-cache`.
Windows archives of comparable tools are 1.5 to 5 MiB; Roj’s size is unmeasured.

## Alternatives considered

Track latest stable with no stated floor.

## Consequences

The build time and gate time are unknown until the project exists.

## Traces to

Spec chapter 7.
