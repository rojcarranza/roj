# ADR-0024: Releases with `dist`, five targets, one shell installer, unsigned first

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

Windows needs Microsoft’s C++ build tools to build Rust by default, so users need ready-made files.
The author wants Git Bash or WSL Ubuntu on Windows.

## Decision

`dist` 0.34 builds five targets on GitHub’s own runners with checksums and one shell installer.
The installer detects Git Bash and installs the Windows file, and installs the Linux file in WSL Ubuntu.
There is no PowerShell installer.
The first releases are unsigned; signing is considered only if the Windows side is needed and refused.

## Alternatives considered

A hand-written release workflow; a PowerShell installer; `cargo install` as the main route; signing from the start.

## Consequences

Windows may question an unsigned new file, and company policy can make that final; WSL Ubuntu is the next route.
Signing services need an identity check only the owner can pass.

## Traces to

PRD DST-2, DST-3; sources N20.
