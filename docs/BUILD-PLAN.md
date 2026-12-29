# Roj: build plan

Status: approved 2026-12-27

Roj joined the planned way of working with its code already built.
A fix or a feature needs no piece here, unless it touches code whose rule has no proof yet (see [ARCHITECTURE.md, chapter 16](ARCHITECTURE.md#16-rules-to-prove)).
The pieces of the build itself are in [PRD.md, section 7](PRD.md#7-delivery-pieces).

## Pieces

| Done | # | Piece | Needs | Rules | Check | Review | Done when |
|---|---|---|---|---|---|---|---|
| [x] | 1 | The code as it was | - | R1 | `sh scripts/proofs.sh R1` | independent | it joined |
| [ ] | 2 | Prove R2 | 1 | R2 | `sh scripts/proofs.sh R2` | independent | the check passes |
| [ ] | 3 | Prove R3 | 1 | R3 | `sh scripts/proofs.sh R3` | independent | the check passes |
| [ ] | 4 | Prove R4 | 1 | R4 | `sh scripts/proofs.sh R4` | independent | the check passes |
| [x] | 5 | Prove R5 | 1 | R5 | `sh scripts/proofs.sh R5` | independent | the check passes |
| [ ] | 6 | Prove R6 | 1 | R6 | `sh scripts/proofs.sh R6` | independent | the check passes |
| [ ] | 7 | Prove R7 | 1 | R7 | `sh scripts/proofs.sh R7` | independent | the check passes |
| [ ] | 8 | Prove R8 | 1 | R8 | `sh scripts/proofs.sh R8` | independent | the check passes |
| [ ] | 9 | Prove R9 | 1 | R9 | `sh scripts/proofs.sh R9` | independent | the check passes |
| [ ] | 10 | Prove R10 | 1 | R10 | `sh scripts/proofs.sh R10` | independent | the check passes |
| [ ] | 11 | Prove R11 | 1 | R11 | `sh scripts/proofs.sh R11` | independent | the check passes |
| [ ] | 12 | Prove R12 | 1 | R12 | `sh scripts/proofs.sh R12` | independent | the check passes |
| [ ] | 13 | Prove R13 | 1 | R13 | `sh scripts/proofs.sh R13` | independent | the check passes |
| [x] | 14 | Prove R14 | 1 | R14 | `sh scripts/proofs.sh R14` | independent | the check passes |
| [ ] | 15 | Prove R15 | 1 | R15 | `sh scripts/proofs.sh R15` | independent | the check passes |

## Order

Every piece needs only piece 1, so they can be done in any order: the next is the rule whose code a change has to touch.
