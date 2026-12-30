---------------------------- MODULE ToolAllowRun ----------------------------
(***************************************************************************)
(* A collection's script tool, from the moment a person reads it to the     *)
(* moment it starts: roj show, roj tool allow, roj run, and roj update and  *)
(* its undo, on one computer and free to interleave. Covers, in             *)
(* crates/roj-core/src:                                                     *)
(*   tool.rs            (collection_tool: the lock line, entry and script)  *)
(*   allow.rs           (the allow list)                                    *)
(*   commands/run.rs    (ready, private_copy)                               *)
(*   commands/show.rs   (show_tool)                                         *)
(*   commands/tool.rs   (tool_allow)                                        *)
(*   commands/update.rs and update/tools.rs (apply, undo)                   *)
(*                                                                          *)
(* The rule, R4 of docs/ARCHITECTURE.md, chapter 16: Roj runs a             *)
(* collection's script only at a version you allowed. A version is the      *)
(* entry, tools/<name>.toml, and the script it names. The entry holds the   *)
(* interpreter, the fixed arguments and the mark for acting outside the     *)
(* computer: together the "line" the program starts with.                   *)
(*                                                                          *)
(* The script comes in two versions: v1, installed at the start, and v2,    *)
(* which an update brings. Both files of a version are in one folder that   *)
(* an update moves out and in, so a file is of one version or gone, but     *)
(* two reads can meet two versions: each read is a step of its own here.    *)
(* An update, its undo and an allow hold the registry lock, so one of them  *)
(* works at a time; roj run and roj show take no lock.                      *)
(*                                                                          *)
(* FIX is the set of repairs in force, so each can be taken out alone:      *)
(*   "copy":    roj run starts a private copy, checked after it was made    *)
(*              against the lock line and the allow list;                   *)
(*   "version": roj tool allow --version refuses another version;           *)
(*   "undo":    undo puts the allows back as they were before the update;   *)
(*   "once":    the entry is read once, for the line and for the hash;      *)
(*   "shown":   roj show prints the version of the very text it prints.     *)
(* The first three were in version 0.2.1, which still broke R4 without      *)
(* "once". The code now has all five.                                       *)
(*                                                                          *)
(* Not here, so not checked: a stored file that someone edits by hand while *)
(* a command reads it (an edit left in place differs from the lock and is   *)
(* refused), an allow given with no --version, which covers what is stored  *)
(* then, and a script that itself reads other files.                        *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS FIX,        \* which of the five repairs the code has
          MaxMoves,   \* updates and undos begun
          MaxShows    \* times the person reads the tool

Vs == {"v1", "v2"}
None == "none"        \* nothing read, or the folder is away

VARIABLES
  disk,         \* version of the stored folder, None while it is moved
  lockH,        \* version the tool's line in roj.lock names
  allowed,      \* version allow.toml names for the tool
  everAllowed,  \* every version the person ever allowed
  updPc, moves, \* the update or undo under way
  kept,         \* the undo record's allow
  runPc, rAllow, rLock, rLine, rAgain, rText, cLine, cText,
                \* roj run: what each of its reads found; c for its copy
  executed,     \* what was started: the line and the script's text
  manPc, shows, mLock, mLine, mText,  \* the person: what roj show printed
  misread,      \* history: an allow named a version the person did not see
  lostAllow     \* history: an undo left another allow than before the update

store == <<disk, lockH, updPc, moves, kept>>
run == <<runPc, rAllow, rLock, rLine, rAgain, rText, cLine, cText, executed>>
man == <<manPc, shows, mLock, mLine, mText, misread>>
vars == <<store, allowed, everAllowed, run, man, lostAllow>>

Init ==
  /\ disk = "v1" /\ lockH = "v1"
  /\ allowed \in {None, "v1"}
  /\ everAllowed = IF allowed = None THEN {} ELSE {allowed}
  /\ updPc = "idle" /\ moves = 0 /\ kept = None
  /\ runPc = "idle" /\ rAllow = None /\ rLock = None /\ rLine = None
  /\ rAgain = None /\ rText = None /\ cLine = None /\ cText = None
  /\ executed = {}
  /\ manPc = "idle" /\ shows = 0 /\ mLock = None /\ mLine = None /\ mText = None
  /\ misread = FALSE /\ lostAllow = FALSE

(***************************************************************************)
(* roj update --yes takes v1 to v2 and roj update --undo takes it back.     *)
(***************************************************************************)
Undoing == lockH = "v2"
Target == IF Undoing THEN "v1" ELSE "v2"

MoveOut ==
  /\ updPc = "idle" /\ moves < MaxMoves
  /\ moves' = moves + 1
  /\ kept' = IF Undoing THEN kept ELSE allowed
  /\ disk' = None /\ updPc' = "out"
  /\ UNCHANGED <<lockH, allowed, everAllowed, run, man, lostAllow>>

MoveIn ==
  /\ updPc = "out"
  /\ disk' = Target /\ updPc' = "in"
  /\ UNCHANGED <<lockH, moves, kept, allowed, everAllowed, run, man, lostAllow>>

\* An update that fails, or was killed and is rolled back by the next command.
RollBack ==
  /\ updPc \in {"out", "in"}
  /\ disk' = lockH /\ updPc' = "idle"
  /\ UNCHANGED <<lockH, moves, kept, allowed, everAllowed, run, man, lostAllow>>

PutAllowBack ==
  /\ updPc = "in" /\ Undoing
  /\ allowed' = IF "undo" \in FIX THEN kept ELSE allowed
  /\ updPc' = "allows"
  /\ UNCHANGED <<disk, lockH, moves, kept, everAllowed, run, man, lostAllow>>

SaveLock ==
  /\ updPc = IF Undoing THEN "allows" ELSE "in"
  /\ lostAllow' = (lostAllow \/ (Undoing /\ allowed # kept))
  /\ lockH' = Target /\ updPc' = "idle"
  /\ UNCHANGED <<disk, moves, kept, allowed, everAllowed, run, man>>

(***************************************************************************)
(* roj run <tool>                                                           *)
(***************************************************************************)
RunRest == <<store, allowed, everAllowed, man, lostAllow>>

ReadAllow ==
  /\ runPc = "idle"
  /\ rAllow' = allowed /\ runPc' = "allow"
  /\ UNCHANGED <<rLock, rLine, rAgain, rText, cLine, cText, executed, RunRest>>

ReadLock ==
  /\ runPc = "allow"
  /\ rLock' = lockH /\ runPc' = "lock"
  /\ UNCHANGED <<rAllow, rLine, rAgain, rText, cLine, cText, executed, RunRest>>

ReadLine ==
  /\ runPc = "lock"
  /\ rLine' = disk /\ runPc' = "line"
  /\ UNCHANGED <<rAllow, rLock, rAgain, rText, cLine, cText, executed, RunRest>>

\* The entry as it is hashed: the bytes the line came from, or a second read.
HashLine ==
  /\ runPc = "line"
  /\ rAgain' = IF "once" \in FIX THEN rLine ELSE disk
  /\ runPc' = "again"
  /\ UNCHANGED <<rAllow, rLock, rLine, rText, cLine, cText, executed, RunRest>>

ReadText ==
  /\ runPc = "again"
  /\ rText' = disk /\ runPc' = "read"
  /\ UNCHANGED <<rAllow, rLock, rLine, rAgain, cLine, cText, executed, RunRest>>

\* The early check. It refuses, or goes on to the copy.
Early ==
  /\ runPc = "read"
  /\ runPc' = IF rLine # None /\ rAgain = rLock /\ rText = rLock /\ rAllow = rLock
              THEN "checked" ELSE "refused"
  /\ UNCHANGED <<rAllow, rLock, rLine, rAgain, rText, cLine, cText, executed, RunRest>>

StartStored ==
  /\ runPc = "checked" /\ "copy" \notin FIX
  /\ executed' = IF disk = None THEN executed ELSE {[line |-> rLine, text |-> disk]}
  /\ runPc' = "started"
  /\ UNCHANGED <<rAllow, rLock, rLine, rAgain, rText, cLine, cText, RunRest>>

CopyLine ==
  /\ runPc = "checked" /\ "copy" \in FIX
  /\ cLine' = disk /\ runPc' = "copying"
  /\ UNCHANGED <<rAllow, rLock, rLine, rAgain, rText, cText, executed, RunRest>>

CopyText ==
  /\ runPc = "copying"
  /\ cText' = disk /\ runPc' = "copied"
  /\ UNCHANGED <<rAllow, rLock, rLine, rAgain, rText, cLine, executed, RunRest>>

StartCopy ==
  /\ runPc = "copied"
  /\ IF cLine = rLock /\ cText = rLock /\ allowed = rLock
     THEN executed' = {[line |-> rLine, text |-> cText]} /\ runPc' = "started"
     ELSE executed' = executed /\ runPc' = "refused"
  /\ UNCHANGED <<rAllow, rLock, rLine, rAgain, rText, cLine, cText, RunRest>>

(***************************************************************************)
(* The person reads roj show, then gives roj tool allow --version what it   *)
(* printed as the version.                                                  *)
(***************************************************************************)
ManRest == <<store, run, lostAllow>>

ShowLock ==
  /\ manPc = "idle" /\ shows < MaxShows
  /\ shows' = shows + 1
  /\ mLock' = lockH /\ manPc' = "lock"
  /\ UNCHANGED <<mLine, mText, misread, allowed, everAllowed, ManRest>>

ShowLine ==
  /\ manPc = "lock"
  /\ mLine' = disk /\ manPc' = "line"
  /\ UNCHANGED <<shows, mLock, mText, misread, allowed, everAllowed, ManRest>>

ShowText ==
  /\ manPc = "line"
  /\ mText' = disk /\ manPc' = "shown"
  /\ UNCHANGED <<shows, mLock, mLine, misread, allowed, everAllowed, ManRest>>

\* A copy that cannot be read shows no text, and nobody allows what they did not see.
Names(v) == IF "shown" \in FIX THEN mLine = v /\ mText = v ELSE mLock = v

Allow ==
  /\ manPc = "shown" /\ updPc = "idle"
  /\ mLine # None /\ mText # None
  /\ disk = lockH
  /\ "version" \in FIX => Names(lockH)
  /\ allowed' = lockH
  /\ everAllowed' = everAllowed \cup {lockH}
  /\ misread' = (misread \/ mLine # lockH \/ mText # lockH)
  /\ manPc' = "idle"
  /\ UNCHANGED <<shows, mLock, mLine, mText, ManRest>>

LookAgain ==
  /\ manPc = "shown"
  /\ manPc' = "idle"
  /\ UNCHANGED <<shows, mLock, mLine, mText, misread, allowed, everAllowed, ManRest>>

Next ==
  \/ MoveOut \/ MoveIn \/ RollBack \/ PutAllowBack \/ SaveLock
  \/ ReadAllow \/ ReadLock \/ ReadLine \/ HashLine \/ ReadText \/ Early
  \/ StartStored \/ CopyLine \/ CopyText \/ StartCopy
  \/ ShowLock \/ ShowLine \/ ShowText \/ Allow \/ LookAgain

Spec == Init /\ [][Next]_vars

TypeOK ==
  /\ {disk, allowed, kept, rAllow, rLock, rLine, rAgain, rText, cLine, cText,
      mLock, mLine, mText} \subseteq Vs \cup {None}
  /\ lockH \in Vs /\ everAllowed \subseteq Vs
  /\ executed \subseteq [line : Vs, text : Vs]
  /\ moves \in 0..MaxMoves /\ shows \in 0..MaxShows
  /\ updPc \in {"idle", "out", "in", "allows"}

\* Whatever started is one version, its line and its script, and the person allowed it.
R4 ==
  \A e \in executed : e.line = e.text /\ e.text \in everAllowed

\* An allow names the version whose line and text the person read before it.
AllowCoversWhatWasRead == ~misread

\* After roj update --undo the allow is the one from before the update (flows.md, 7).
UndoRestoresAllow == ~lostAllow

\* Probes: the repaired code still reaches these, so TLC must find them.
NeverRunsTheUpdate == \A e \in executed : e.text # "v2"
NeverRefusesACopy == ~(runPc = "refused" /\ cLine # None)
=============================================================================
