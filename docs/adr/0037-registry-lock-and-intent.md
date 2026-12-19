# ADR-0037: One lock for the registry, and an intent record a killed command leaves for the next

Status: written 19 December 2026; in effect once it merges.

## Context

Model checking of Roj's design (finding R1) showed that two commands that change the registry at once, such as two `roj add` or an `add` beside an `update`, each read `roj.toml` and `roj.lock`, and the slower one saved its stale copy over the faster one's work: a skill left unmanaged, an update behind, a removal undone.
Finding R2 showed that a command killed between copying files and saving the lock leaves a skill unmanaged, behind or missing, with no undo record.
Both were reproduced with the real program.

## Decision

- `roj add`, `roj update` (and `--undo`), `roj remove` (with `--unused` and `--undo`), `roj doctor --fix`, `roj tool add` and `remove`, and `roj setup` take the registry lock, a lock on `registry.lock` in the data folder, before they read anything, and keep it until they end. Every read is then the latest and a save cannot replace a newer one. The operating system frees the lock when the program ends however it ends, so there is no stale lock file. A command waits up to two minutes, then fails and says what it waited for.
- Each of those commands writes down what it is about to do in `registry.intent` (moves, folders and files it makes, the lock and manifest as they stood) before it does it, and deletes the file as its last step. A command that is killed leaves the file; the next command, of any kind, takes the lock, undoes what the file lists, and deletes it before it reads the registry.
- Debug builds read `ROJ_TEST_ABORT_AFTER_INTENT_WRITES` and end the program after that many writes of the file, so a test can kill a command at every step. Release builds have no such code.

## Alternatives considered

- Lock only around each save and re-read the manifest and lock there: a fetch and a plan made from the old registry would still be applied. Rejected for the plan of `update`.
- A lock file made with `create_new` and a process id: needs stale-lock detection and breaks when a program is killed.

## Consequences

Registry commands run one after another; a slow fetch or a question to the person holds the lock, and a second command waits for it.
A copy of the data folder made while a command runs may carry `registry.intent`; the next command rolls it back.
