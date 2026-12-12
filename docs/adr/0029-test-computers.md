# ADR-0029: Test on a Mac, a Linux computer and a Windows virtual machine

Status: written 11 December 2026 with the first documents; in effect once they merge.

## Context

The work computer must not be used to test Git Bash and WSL Ubuntu.

## Decision

The crew tests on a Mac, a Linux computer and a Windows 11 VM, in Git Bash and in WSL Ubuntu.
A Linux computer with KVM and nested virtualisation can host the VM.
The owner’s click comes before Windows is downloaded.
The gate also runs the Git Bash install on the Windows runner at every change.
A managed work computer’s first install is use, not a test.

## Alternatives considered

Test on the work computer; skip Windows.

## Consequences

A VM cannot show a company’s policy and security tools.

## Traces to

PRD DST-4; sources N25.
