# ADR-0037: One lock for the registry, and an intent record a killed command leaves for the next

Status: written 19 December 2026; in effect once it merges.

## Context

Model checking of Roj's design (finding R1) showed that two commands that change the registry at once, such as two `roj add` or an `add` beside an `update`, each read `roj.toml` and `roj.lock`, and the slower one saved its stale copy over the faster one's work: a skill left unmanaged, an update behind, a removal undone.
Finding R2 showed that a command killed between copying files and saving the lock leaves a skill unmanaged, behind or missing, with no undo record.
Both were reproduced with the real program.

## Decision

- `roj add`, `roj add --prefer`, `roj update` (and `--undo`), `roj remove` (with `--unused` and `--undo`), `roj doctor --fix`, `roj tool add`, `remove` and `allow`, `roj setup` and `roj route --refresh` (ADR-0045) take the registry lock, a lock on `registry.lock` in the data folder, for their writes.
  The operating system frees it when the program ends however it ends, so there is no stale lock file.
  A command waits up to two minutes, then fails with a `state` error that says what it waited for; a refresh waits only what is left of its five seconds, and its route goes on.
- `roj add`, `roj update` and `roj remove --unused` plan, fetch and ask without the lock, so a slow fetch or an open question holds no other command.
  They take the lock after the person's yes, read `roj.toml` and `roj.lock` again, and fail with `conflict` if the lines they planned from changed meanwhile.
- `roj add`, `roj update` and `roj remove` (each with its undo) write down what they are about to do in `registry.intent` (moves, folders and files they make, old lock and manifest text) before they do it, and delete the file when their changes stand; deleting old undo records comes after.
  A command that is killed leaves the file; the next command, of any kind, takes the lock and undoes what the file lists before it reads the registry.
  If a step cannot be undone, the file stays and the command fails naming the step.
  Recovery works in stages, and none runs after one that failed, because a later stage deletes the folder that holds what an earlier one could not move back.
  What is undone is struck off the file at once, so a recovery that was itself stopped goes on from there and never undoes a step twice.
  An undo across the machine and the project is one intent, so a kill puts both scopes back.
- A move back whose old parent folder is gone makes that folder again.
  It never counts as done: a command that failed deletes its scratch folder, which its last moves came from, and skipping such a move left the new copy in the old one's place and then deleted the old one.
  A move back to a place where something else stands now fails and names both places, so neither copy is lost.
  Only a clear "nothing is there" means there is nothing to move back; a question the system could not answer is a failed step.
- Debug builds read test hooks, so tests can kill a command at every step, hold one at a known point and know when another waits: `ROJ_TEST_ABORT_AFTER_INTENT_WRITES` ends the program after that many writes of the intent file; `ROJ_TEST_PAUSE_AT_INTENT_WRITE` and `ROJ_TEST_PAUSE_BEFORE_LOCK` (the second just before the lock is taken) hold it, signalling through pipes in the folder `ROJ_TEST_PAUSE_DIR` names; `ROJ_TEST_LOCK_WAITING` is a pipe written when a command first has to wait for the lock.
  Release builds have no such code.

## Alternatives considered

- Hold the lock for the whole command: simpler, but a slow fetch or an open question would hold every other registry command and fail it after two minutes.
  Rejected.
- A lock file made with `create_new` and a process id: needs stale-lock detection and breaks when a program is killed.

## Consequences

Registry writes run one after another; the only waiting is for another command's writes, never for its fetch or its questions, except `roj doctor --fix`: it asks nothing and runs only on a damaged registry, so it fetches a missing copy while it holds the lock rather than re-checking after the fetch.
A copy of the data folder made while a command runs may carry `registry.intent`; the next command rolls it back.
Recovery saves the intent after each move it undoes, so on a full disk it can stop until there is room; it then loses nothing and the next command goes on.
