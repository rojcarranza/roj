# ADR-0044: Roj's saves are flushed to disk, so a power cut leaves no file empty

Status: written 25 December 2026; in effect once it merges.

## Context

Roj saved a file by writing a temporary copy and renaming it over the target, and flushed neither.
That keeps readers and a killed command safe, but not a power cut: the disk may take the rename before the content, and give back an empty or cut file under the right name.
An empty `registry.intent` stops every command until someone moves it away, a cut `roj.lock` is refused, and an empty `roj.toml` shows every skill as unmanaged.
No report of this happening is known.
The order of steps comes from a comparison with Blood's durable save; no code was taken from it.

## Decision

- Every whole-file save through `atomic_file` writes the temporary file, flushes it, closes it, renames it over the target and then flushes the target's folder.
  The record the store keeps of each installed skill and the time of the last sync are saved the same way.
- A filesystem that answers that it offers no flush, such as a Mac's network share, is saved to without one; every other refused flush is an error.
- The machine id is saved the same way, under a lock of its own, and an empty one is replaced.
- A rollback counts a file that already reads as it did before as put back, so a refused flush cannot leave `registry.intent` behind.
- A failure before the rename removes the temporary file and leaves the target alone.
  A failed folder flush keeps the new file and reports the error.
- Folders are flushed on Linux and macOS only; Windows offers no such call for a folder.
- A command that succeeded flushes the data folder after it deletes `registry.intent` and before it deletes the set-aside folders.
  If that flush fails, the folders stay.
- A rollback puts `roj.lock` and `roj.toml` back with the same save.
- Debug builds read two more test hooks: `ROJ_TEST_FILE_STEPS` names a file each step is added to, and `ROJ_TEST_FAIL_FILE_STEP` makes one step fail.
- `clippy.toml` refuses the standard library calls that write, rename, copy, create or open a file for writing, so product code makes them only in `atomic_file`.
  Appends and lock files go through helpers there that do not flush; tests are exempt.
  The voice listener, which shares no code with roj, has its own empty `clippy.toml`.

## Alternatives considered

- Flush only the file: the rename itself could still be lost, and with it the intent that must reach the disk before the moves it lists.
- Write the intent less often, to flush less: a step done before it is written down could not be undone.
  Not needed at the measured cost.
- A database: a new dependency for a few small files.

## Consequences

Each save waits for the disk, and `roj add` writes the intent before every step, so it waits many times.

Not covered:

- Copied skill files are not flushed.
  Roj compares each skill with its lock, so a damaged copy shows as edited.
- Moves of skill folders, and newly made folders, are not flushed into the folders that hold them.
- Appends to the journal, the ledger and the forgotten list are not flushed, so a cut can lose or shorten their last lines.
- On a filesystem that offers no flush, a power cut can still empty a file.
- No power was cut to test this.
  The tests check the order of the program's steps.
