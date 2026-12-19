---------------------------- MODULE ToolAllowRun ----------------------------
(***************************************************************************)
(* A collection's script tool: `roj run`, `roj show`, `roj tool allow`,    *)
(* `roj update --yes` and `roj update --undo`, all on one computer, all    *)
(* free to interleave (two agent sessions, a person and an agent).         *)
(*                                                                         *)
(* One tool; its script exists in two versions, v1 (installed and allowed  *)
(* at the start) and v2 (upstream, never allowed by anyone).               *)
(*                                                                         *)
(* Code as written (Fixed = FALSE):                                        *)
(*  - roj run: tool.rs:379-380 hashes the stored files and compares with   *)
(*    the lock line; tool.rs:396 checks allow.toml for that hash;          *)
(*    run.rs:92 refuses unless both hold; run.rs:108-123 then starts the   *)
(*    interpreter with the script's PATH (run.rs:110-114), and the         *)
(*    interpreter reads whatever file is at that path when it opens it.    *)
(*  - roj update: update/tools.rs:173-178 renames the stored tools folder  *)
(*    into the undo record and the staged v2 folder into its place; then   *)
(*    update.rs:755 saves the lock with v2's hash.  allow.toml untouched.  *)
(*  - roj update --undo: update/tools.rs:194-197 moves the folders back,   *)
(*    undo.rs:183 saves the lock with v1's hash.  allow.toml untouched.    *)
(*  - roj tool allow: commands/tool.rs:285-329 allows the hash on the lock *)
(*    line when the stored copy matches it, whatever the person read;      *)
(*    allow.rs:84 keeps one entry per tool name, dropping the older hash.  *)
(*                                                                         *)
(* Proposed design (Fixed = TRUE):                                         *)
(*  - roj run copies the script into its own scratch folder, hashes that   *)
(*    copy, checks the allow against that hash, and runs the copy.         *)
(*  - roj tool allow takes the version `roj show` printed                  *)
(*    (`--version <hash>`) and refuses when the stored version differs.    *)
(*  - the update undo record keeps the allow entries as they were, and     *)
(*    `roj update --undo` puts them back (flows.md 7.5 promises this).     *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets, TLC

CONSTANTS Fixed

Vs == {"v1", "v2"}
NoV == "none"

VARIABLES disk,       \* version of the stored script (store/tools/<source>)
          lockH,      \* version named by the tool's line in roj.lock
          allowed,    \* version allow.toml names for the tool (one per name)
          everAllowed,\* every version a person ever allowed
          shown,      \* the version the person last read with `roj show`
          runPc, checked, executed,
          updPc, allowAtUpdate,
          personPc,
          allowedUnread \* history: an allow named a version other than the one read

vars == <<disk, lockH, allowed, everAllowed, shown, runPc, checked, executed,
          updPc, allowAtUpdate, personPc, allowedUnread>>

Init ==
  /\ disk = "v1" /\ lockH = "v1"
  /\ allowed = "v1" /\ everAllowed = {"v1"}
  /\ shown = "v1"
  /\ runPc = "idle" /\ checked = NoV /\ executed = {}
  /\ updPc = "idle" /\ allowAtUpdate = NoV
  /\ personPc = "idle" /\ allowedUnread = FALSE

(* roj run <tool> *)
RunCheck ==
  /\ runPc = "idle"
  /\ disk = lockH           \* stored copy matches the lock (tool.rs:380)
  /\ allowed = disk         \* allow.toml names this hash (tool.rs:396, run.rs:158)
  /\ checked' = disk
  /\ runPc' = "checked"
  /\ UNCHANGED <<disk, lockH, allowed, everAllowed, shown, executed, updPc, allowAtUpdate, personPc, allowedUnread>>

RunExec ==                  \* the interpreter opens the script
  /\ runPc = "checked"
  /\ executed' = executed \cup {IF Fixed THEN checked ELSE disk}
  /\ runPc' = "done"
  /\ UNCHANGED <<disk, lockH, allowed, everAllowed, shown, checked, updPc, allowAtUpdate, personPc, allowedUnread>>

(* roj update --yes, then later roj update --undo, by one agent *)
UpdMove ==
  /\ updPc = "idle"
  /\ disk' = "v2"
  /\ allowAtUpdate' = allowed
  /\ updPc' = "moved"
  /\ UNCHANGED <<lockH, allowed, everAllowed, shown, runPc, checked, executed, personPc, allowedUnread>>
UpdLock ==
  /\ updPc = "moved"
  /\ lockH' = "v2"
  /\ updPc' = "updated"
  /\ UNCHANGED <<disk, allowed, everAllowed, shown, runPc, checked, executed, allowAtUpdate, personPc, allowedUnread>>
UndoMove ==
  /\ updPc = "updated"
  /\ disk' = "v1"
  /\ updPc' = "undoing"
  /\ UNCHANGED <<lockH, allowed, everAllowed, shown, runPc, checked, executed, allowAtUpdate, personPc, allowedUnread>>
UndoLock ==
  /\ updPc = "undoing"
  /\ lockH' = "v1"
  /\ allowed' = IF Fixed THEN allowAtUpdate ELSE allowed
  /\ updPc' = "undone"
  /\ UNCHANGED <<disk, everAllowed, shown, runPc, checked, executed, allowAtUpdate, personPc, allowedUnread>>

(* The person reads the script, then allows it *)
Show ==
  /\ personPc = "idle" /\ allowedUnread = FALSE
  /\ shown' = disk
  /\ personPc' = "read"
  /\ UNCHANGED <<disk, lockH, allowed, everAllowed, runPc, checked, executed, updPc, allowAtUpdate, allowedUnread>>
Allow ==
  /\ personPc = "read"
  /\ disk = lockH                      \* "stored copy matches the lock" (tool.rs:300)
  /\ IF Fixed THEN lockH = shown ELSE TRUE   \* --version must match what was read
  /\ allowed' = lockH
  /\ everAllowed' = everAllowed \cup {lockH}
  /\ personPc' = "allowed"
  /\ allowedUnread' = (lockH # shown)
  /\ UNCHANGED <<disk, lockH, shown, runPc, checked, executed, updPc, allowAtUpdate>>

Next == RunCheck \/ RunExec \/ UpdMove \/ UpdLock \/ UndoMove \/ UndoLock \/ Show \/ Allow

Spec == Init /\ [][Next]_vars

(* INVARIANT RunsOnlyAllowed: every version `roj run` executed is one a   *)
(* person allowed.  Rules out running a changed script nobody allowed.    *)
RunsOnlyAllowed == executed \subseteq everAllowed

(* INVARIANT AllowCoversWhatWasRead: an allow names the version the person *)
(* read before saying yes, not one that arrived in between.               *)
AllowCoversWhatWasRead == ~allowedUnread

(* INVARIANT UndoRestoresAllow: after `roj update --undo` the allow state  *)
(* is as it was before the update (flows.md section 7, step 5).            *)
UndoRestoresAllow == updPc = "undone" => allowed = allowAtUpdate

TypeOK == disk \in Vs /\ lockH \in Vs /\ allowed \in Vs \cup {NoV}
=============================================================================
