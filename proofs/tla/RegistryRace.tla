---------------------------- MODULE RegistryRace ----------------------------
(***************************************************************************)
(* R5: commands that run at the same time, or are killed part-way, never   *)
(* lose a registered skill or what another command saved.                  *)
(*                                                                         *)
(* Roj's registry on one computer: the manifest (roj.toml), the lock       *)
(* (roj.lock) and the store (working copy + meta) of one scope, written by *)
(* `roj add`, `roj update`, `roj update --undo`, `roj remove` and          *)
(* `roj route --refresh` (ADR 0045), with a person editing a working copy. *)
(*                                                                         *)
(* Each process runs one command as the sequence of file-system steps the  *)
(* code takes, in the code's order (file:line in the comments).  Between   *)
(* any two steps another Roj process may run its own steps (two agent      *)
(* sessions, Infinitary crewmates sharing one ROJ_HOME, a person in a      *)
(* terminal), and with Crash = TRUE a process may be killed (kill -9,      *)
(* power loss, a closed terminal) between any two steps.  The in-memory    *)
(* Rollback only runs on an error return, never on a kill, so a kill       *)
(* leaves the files exactly as the last step wrote them.                   *)
(*                                                                         *)
(* Fixed = FALSE models the code before ADR 0037: no inter-process lock    *)
(* around manifest/lock/store, and each command saves the copy it loaded   *)
(* first.  Fixed = TRUE models the built design: (1) an exclusive registry *)
(* lock file taken AFTER the fetch and the person's yes, (2) manifest and  *)
(* lock re-read and re-checked under that lock, (3) an intent record       *)
(* written under the lock before the first change and removed after the    *)
(* last, and (4) the next Roj command that takes the lock rolls back an    *)
(* intent left by a killed process.                                        *)
(*                                                                         *)
(* Abstraction: one source per skill; commits c1 (installed / pinned) and  *)
(* c2 (upstream after an update); a skill's working copy is represented by *)
(* the commit its meta names ("none" = no working copy); the update undo   *)
(* record of the scope is `urec`.                                          *)
(*                                                                         *)
(* The refresh's rules, for every order of its steps with one other        *)
(* command or a person's edits:                                            *)
(*  - a refresh never changes a source that the computer's own roj.toml    *)
(*    does not follow (OnlyFollowed);                                      *)
(*  - a refresh never loses a person's edit (EditKept) or another          *)
(*    command's registration (AddSticks).                                  *)
(* A person takes no lock, so an edit saved after the refresh's last look  *)
(* (crates/roj-core/src/commands/update.rs, `still_current`) and before    *)
(* its move goes into the undo record, where `roj update --undo` finds it. *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets, TLC

CONSTANTS Scenarios, \* which commands run at once: one of these is picked at the start (see below)
          Crash,     \* may a process be killed between steps?
          Fixed      \* FALSE = code before ADR 0037, TRUE = built design

Skills == {"a", "b"}
None == "none"
Commits == {"c1", "c2"}
\* "mine" and "mine2": a working copy holding a person's first or second edit.
Edits == {"mine", "mine2"}
Val == Commits \cup Edits \cup {None}
NoRec == [s |-> None, before |-> None, after |-> None]   \* no update undo record
Add(s) == [cmd |-> "add", s |-> s]
Upd(s) == [cmd |-> "update", s |-> s]
Rem(s) == [cmd |-> "remove", s |-> s]
Undo == [cmd |-> "undo", s |-> "a"]
Ref(s) == [cmd |-> "refresh", s |-> s]
Unfollow(s) == [cmd |-> "unfollow", s |-> s]
Person(s) == [cmd |-> "person", s |-> s]

(* Scenarios: the commands that run, one per process, and the start.       *)
(*  AddAdd    : `roj add A` and `roj add B` at once, nothing registered.   *)
(*  UpdateAdd : `roj update a` and `roj add b` at once, a at c1.           *)
(*  UndoAdd   : `roj update --undo` (a went c1 -> c2) and `roj add b`.     *)
(*  RemoveAdd : `roj remove a` and `roj add b` at once, a at c1.           *)
(*  Add, Update, Remove, Refresh : one command alone (for Crash = TRUE).   *)
(*  RefreshAdd, RefreshRemove, RefreshUpdate, RefreshRefresh : a refresh   *)
(*               of followed a and `roj add b`, `roj remove a`,            *)
(*               `roj update a`, or another refresh.                       *)
(*  RefreshUndo : a refresh and `roj update --undo` (a went c1 -> c2).     *)
(*  RefreshUnfollow : a refresh and `roj add a --no-follow`.               *)
(*  RefreshEdit : a refresh while a person edits a's working copy.         *)
(*  RefreshNotFollowed : a refresh with a registered but not followed.     *)
VARIABLE scenario
Prog ==
  CASE scenario = "AddAdd"    -> ("p1" :> Add("a") @@ "p2" :> Add("b"))
    [] scenario = "UpdateAdd" -> ("p1" :> Upd("a") @@ "p2" :> Add("b"))
    [] scenario = "UndoAdd"   -> ("p1" :> Undo     @@ "p2" :> Add("b"))
    [] scenario = "RemoveAdd" -> ("p1" :> Rem("a") @@ "p2" :> Add("b"))
    [] scenario = "Add"       -> ("p1" :> Add("a"))
    [] scenario = "Update"    -> ("p1" :> Upd("a"))
    [] scenario = "Remove"    -> ("p1" :> Rem("a"))
    [] scenario = "Refresh"         -> ("p1" :> Ref("a"))
    [] scenario = "RefreshAdd"      -> ("p1" :> Ref("a") @@ "p2" :> Add("b"))
    [] scenario = "RefreshRemove"   -> ("p1" :> Ref("a") @@ "p2" :> Rem("a"))
    [] scenario = "RefreshUpdate"   -> ("p1" :> Ref("a") @@ "p2" :> Upd("a"))
    [] scenario = "RefreshUndo"     -> ("p1" :> Ref("a") @@ "p2" :> Undo)
    [] scenario = "RefreshRefresh"  -> ("p1" :> Ref("a") @@ "p2" :> Ref("a"))
    [] scenario = "RefreshUnfollow" -> ("p1" :> Ref("a") @@ "p2" :> Unfollow("a"))
    [] scenario = "RefreshEdit"     -> ("p1" :> Ref("a") @@ "p2" :> Person("a"))
    [] scenario = "RefreshNotFollowed" -> ("p1" :> Ref("a"))
Procs == DOMAIN Prog
InitFollow == IF scenario = "RefreshNotFollowed" THEN {} ELSE {"a"}
InitReg == IF scenario \in {"AddAdd", "Add"} THEN {} ELSE {"a"}
InitCommit == IF scenario \in {"UndoAdd", "RefreshUndo"} THEN "c2" ELSE "c1"
InitUrec == IF scenario \in {"UndoAdd", "RefreshUndo"} THEN [s |-> "a", before |-> "c1", after |-> "c2"] ELSE NoRec


VARIABLES manifest,  \* SUBSET Skills: sources with a [[source]] table in roj.toml
          lock,      \* [Skills -> Val]: commit on the skill's line in roj.lock
          work,      \* [Skills -> Val]: commit of the stored working copy (meta.toml)
          urec,      \* update undo record: None or [s, before, after]
          pc,        \* [Procs -> step name]
          res,       \* [Procs -> "run" | "ok" | "fail" | "crashed"]
          lm, ll,    \* per process: the manifest / lock the process loaded
          saved,     \* per process: undo record parked aside by an update
          holder,    \* Fixed only: who holds the registry lock file
          intent,    \* Fixed only: None or the files as they stood before a command
          follow,    \* SUBSET Skills: sources whose roj.toml table says follow
          planW,      \* per refresh: the working copy it planned from
          last,      \* the person's latest edit, or None
          late,      \* that edit was saved after a refresh's last look
          kept,      \* the working copy a refresh moved into its undo record
          wrote      \* sources a refresh wrote while they were not followed

extra == <<follow, planW, last, late, kept, wrote>>
vars == <<scenario, manifest, lock, work, urec, pc, res, lm, ll, saved, holder, intent, extra>>

Snapshot == [on |-> TRUE, m |-> manifest, l |-> lock, w |-> work, u |-> urec]
NoIntent == [on |-> FALSE, m |-> {}, l |-> [s \in Skills |-> None], w |-> [s \in Skills |-> None], u |-> NoRec]

Init ==
  /\ scenario \in Scenarios
  /\ manifest = InitReg
  /\ lock = [s \in Skills |-> IF s \in InitReg THEN InitCommit ELSE None]
  /\ work = [s \in Skills |-> IF s \in InitReg THEN InitCommit ELSE None]
  /\ urec = InitUrec
  /\ pc = [p \in Procs |-> "start"]
  /\ res = [p \in Procs |-> "run"]
  /\ lm = [p \in Procs |-> {}]
  /\ ll = [p \in Procs |-> [s \in Skills |-> None]]
  /\ saved = [p \in Procs |-> NoRec]
  /\ holder = None
  /\ intent = NoIntent
  /\ follow = InitFollow
  /\ planW = [p \in Procs |-> None]
  /\ last = None
  /\ late = FALSE
  /\ kept = None
  /\ wrote = {}

Goto(p, step) == pc' = [pc EXCEPT ![p] = step]
Finish(p, r) ==
  /\ pc' = [pc EXCEPT ![p] = "done"]
  /\ res' = [res EXCEPT ![p] = r]
  \* Fixed: a finished command drops its intent and releases the lock.
  /\ IF Fixed /\ holder = p
       THEN /\ holder' = None
            /\ intent' = IF r = "ok" \/ r = "fail" THEN NoIntent ELSE intent
       ELSE UNCHANGED <<holder, intent>>

(* Fixed only: take the registry lock; roll back an intent a killed        *)
(* process left; re-read manifest and lock under the lock.                 *)
Acquire(p, next) ==
  /\ holder = None
  /\ holder' = p
  /\ LET base == IF intent.on THEN intent ELSE Snapshot IN
       /\ manifest' = base.m /\ lock' = base.l /\ work' = base.w /\ urec' = base.u
       /\ lm' = [lm EXCEPT ![p] = base.m]
       /\ ll' = [ll EXCEPT ![p] = base.l]
       /\ intent' = [base EXCEPT !.on = TRUE]   \* the intent record of this command
  /\ Goto(p, next)
  /\ UNCHANGED <<res, saved>>

----------------------------------------------------------------------------
(* roj add <source>   (commands/add.rs, commands/add/steps.rs)             *)
(*   add.rs:44,46   load manifest and lock                                  *)
(*   add.rs:58      fetch (git, can take minutes)                           *)
(*   add.rs:65      pick_fresh: skills not yet in the LOADED lock           *)
(*   add.rs:66      check_no_stray_copies: a working copy on disk refuses   *)
(*   add.rs:72      trust.confirm: the person's yes (can take minutes)      *)
(*   add.rs:86      install_copies writes the store                         *)
(*   add.rs:127 -> steps.rs:237  lock.save then manifest.save, both from    *)
(*                  the copies loaded at add.rs:44,46                       *)
(* An add whose skill is already in the loaded lock still re-saves both.   *)
AddStep(p, s) ==
  \/ /\ pc[p] = "start"
     /\ lm' = [lm EXCEPT ![p] = manifest]
     /\ ll' = [ll EXCEPT ![p] = lock]
     /\ Goto(p, "check")
     /\ UNCHANGED <<manifest, lock, work, urec, res, saved, holder, intent>>
  \/ /\ pc[p] = "check"           \* after the fetch; before the yes
     /\ IF ll[p][s] = None /\ work[s] # None
          THEN /\ Finish(p, "fail")       \* "already has a working copy, which this add would write over"
               /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved>>
          ELSE /\ Goto(p, IF Fixed THEN "acquire" ELSE "install")
               /\ UNCHANGED <<manifest, lock, work, urec, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "acquire" /\ Fixed  \* after the yes: lock, re-read, re-check
     /\ Acquire(p, "recheck")
  \/ /\ pc[p] = "recheck"
     /\ IF ll[p][s] = None /\ work[s] # None
          THEN /\ Finish(p, "fail")
               /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved>>
          ELSE /\ Goto(p, "install")
               /\ UNCHANGED <<manifest, lock, work, urec, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "install"
     /\ work' = IF ll[p][s] = None THEN [work EXCEPT ![s] = "c1"] ELSE work
     /\ Goto(p, "savelock")
     /\ UNCHANGED <<manifest, lock, urec, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "savelock"
     /\ lock' = IF ll[p][s] = None THEN [ll[p] EXCEPT ![s] = "c1"] ELSE ll[p]
     /\ Goto(p, "savemanifest")
     /\ UNCHANGED <<manifest, work, urec, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "savemanifest"
     /\ manifest' = lm[p] \cup {s}
     /\ Finish(p, "ok")
     /\ UNCHANGED <<lock, work, urec, lm, ll, saved>>

----------------------------------------------------------------------------
(* roj update <skill>   (commands/update.rs)                               *)
(*   update.rs:50   skills_in reads the state from disk; plan + fetch       *)
(*   update.rs:82   the yes for changed scripts                             *)
(*   update.rs:667  apply_scope loads the lock                              *)
(*   update.rs:669  the last undo record is renamed aside ("parked")        *)
(*   update.rs:684-708 old working copy into the record slot, new one in,   *)
(*                  meta written                                            *)
(*   update.rs:750  record.json written                                     *)
(*   update.rs:755  lock saved from the copy loaded at 667                  *)
(*   update.rs:654  the parked record is deleted                            *)
UpdateStep(p, s) ==
  \/ /\ pc[p] = "start"
     /\ IF s \in manifest /\ lock[s] # None /\ work[s] # None /\ lock[s] # "c2"
          THEN /\ Goto(p, IF Fixed THEN "acquire" ELSE "apply")
               /\ UNCHANGED <<manifest, lock, work, urec, res, lm, ll, saved, holder, intent>>
          ELSE /\ Finish(p, "fail")
               /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved>>
  \/ /\ pc[p] = "acquire" /\ Fixed
     /\ Acquire(p, "recheck")
  \/ /\ pc[p] = "recheck"
     /\ IF s \in manifest /\ ll[p][s] # None /\ work[s] # None /\ ll[p][s] # "c2"
          THEN /\ Goto(p, "park")
               /\ UNCHANGED <<manifest, lock, work, urec, res, lm, ll, saved, holder, intent>>
          ELSE /\ Finish(p, "fail")
               /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved>>
  \/ /\ pc[p] = "apply"
     /\ ll' = [ll EXCEPT ![p] = lock]
     /\ Goto(p, "park")
     /\ UNCHANGED <<manifest, lock, work, urec, res, lm, saved, holder, intent>>
  \/ /\ pc[p] = "park"
     /\ saved' = [saved EXCEPT ![p] = urec]
     /\ urec' = NoRec
     /\ Goto(p, "move")
     /\ UNCHANGED <<manifest, lock, work, res, lm, ll, holder, intent>>
  \/ /\ pc[p] = "move"
     /\ work' = [work EXCEPT ![s] = "c2"]
     /\ Goto(p, "record")
     /\ UNCHANGED <<manifest, lock, urec, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "record"
     /\ urec' = [s |-> s, before |-> ll[p][s], after |-> "c2"]
     /\ Goto(p, "savelock")
     /\ UNCHANGED <<manifest, lock, work, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "savelock"
     /\ lock' = [ll[p] EXCEPT ![s] = "c2"]
     /\ Finish(p, "ok")
     /\ UNCHANGED <<manifest, work, urec, lm, ll, saved>>

----------------------------------------------------------------------------
(* roj update --undo   (commands/update/undo.rs)                           *)
(*   undo.rs:33-41  every record line must equal the lock line, else refuse *)
(*   undo.rs:126    undo_scope loads the lock again                         *)
(*   undo.rs:133-158 working copy and meta moved back                       *)
(*   undo.rs:183    lock saved from the copy loaded at 126                  *)
(*   undo.rs:193    record folder removed                                   *)
UndoStep(p) ==
  \/ /\ pc[p] = "start"
     /\ IF urec # NoRec /\ lock[urec.s] = urec.after
          THEN /\ Goto(p, IF Fixed THEN "acquire" ELSE "load")
               /\ UNCHANGED <<manifest, lock, work, urec, res, lm, ll, saved, holder, intent>>
          ELSE /\ Finish(p, "fail")
               /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved>>
  \/ /\ pc[p] = "acquire" /\ Fixed
     /\ Acquire(p, "recheck")
  \/ /\ pc[p] = "recheck"
     /\ IF urec # NoRec /\ ll[p][urec.s] = urec.after
          THEN /\ Goto(p, "moves")
               /\ UNCHANGED <<manifest, lock, work, urec, res, lm, ll, saved, holder, intent>>
          ELSE /\ Finish(p, "fail")
               /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved>>
  \/ /\ pc[p] = "load"
     /\ ll' = [ll EXCEPT ![p] = lock]
     /\ Goto(p, "moves")
     /\ UNCHANGED <<manifest, lock, work, urec, res, lm, saved, holder, intent>>
  \/ /\ pc[p] = "moves"
     /\ urec # NoRec
     /\ work' = [work EXCEPT ![urec.s] = urec.before]
     /\ Goto(p, "savelock")
     /\ UNCHANGED <<manifest, lock, urec, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "savelock"
     /\ urec # NoRec
     /\ lock' = [ll[p] EXCEPT ![urec.s] = urec.before]
     /\ Goto(p, "rmrecord")
     /\ UNCHANGED <<manifest, work, urec, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "rmrecord"
     /\ urec' = NoRec
     /\ Finish(p, "ok")
     /\ UNCHANGED <<manifest, lock, work, lm, ll, saved>>

----------------------------------------------------------------------------
(* roj remove <skill>   (commands/remove.rs)                               *)
(*   remove.rs:28   targets resolved from the state on disk                 *)
(*   remove.rs:440-441 load manifest and lock                               *)
(*   remove.rs:560  working copy moved into the remove record               *)
(*   remove.rs:500  record.json written                                     *)
(*   remove.rs:505  lock saved; remove.rs:510 manifest saved                *)
RemoveStep(p, s) ==
  \/ /\ pc[p] = "start"
     /\ IF lock[s] # None \/ s \in manifest
          THEN /\ Goto(p, IF Fixed THEN "acquire" ELSE "load")
               /\ UNCHANGED <<manifest, lock, work, urec, res, lm, ll, saved, holder, intent>>
          ELSE /\ Finish(p, "fail")
               /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved>>
  \/ /\ pc[p] = "acquire" /\ Fixed
     /\ Acquire(p, "move")
  \/ /\ pc[p] = "load"
     /\ lm' = [lm EXCEPT ![p] = manifest]
     /\ ll' = [ll EXCEPT ![p] = lock]
     /\ Goto(p, "move")
     /\ UNCHANGED <<manifest, lock, work, urec, res, saved, holder, intent>>
  \/ /\ pc[p] = "move"
     /\ work' = [work EXCEPT ![s] = None]
     /\ Goto(p, "savelock")
     /\ UNCHANGED <<manifest, lock, urec, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "savelock"
     /\ lock' = [ll[p] EXCEPT ![s] = None]
     /\ Goto(p, "savemanifest")
     /\ UNCHANGED <<manifest, work, urec, res, lm, ll, saved, holder, intent>>
  \/ /\ pc[p] = "savemanifest"
     /\ manifest' = lm[p] \ {s}
     /\ Finish(p, "ok")
     /\ UNCHANGED <<lock, work, urec, lm, ll, saved>>

----------------------------------------------------------------------------
(* roj route --refresh   (commands/update.rs `refresh`, follow.rs)         *)
(*   follow.rs `sources`   only the computer's followed sources            *)
(*   plan                  reads the line, the lock and the working copy,  *)
(*                         fetches and merges; no lock is held             *)
(*   registry_lock_within  the lock, after the plan                        *)
(*   still_current         lock line, source line (follow included) and    *)
(*                         working copy are as planned, else nothing       *)
(*   apply_scope           the lock file read again, then as `roj update`  *)
RefreshStep(p, s) ==
  \/ /\ pc[p] = "start"
     /\ IF s \in follow /\ s \in manifest /\ lock[s] \notin {None, "c2"} /\ work[s] # None
          THEN \/ /\ lm' = [lm EXCEPT ![p] = manifest]
                  /\ ll' = [ll EXCEPT ![p] = lock]
                  /\ planW' = [planW EXCEPT ![p] = work[s]]
                  /\ Goto(p, "acquire")
                  /\ UNCHANGED <<manifest, lock, work, urec, res, saved, holder, intent,
                                 follow, last, late, kept, wrote>>
               \/ /\ work[s] \in Edits           \* the edit and upstream clash: left alone
                  /\ Finish(p, "fail")
                  /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved, extra>>
          ELSE /\ Finish(p, "fail")
               /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved, extra>>
  \/ /\ pc[p] = "acquire"
     /\ holder = None
     /\ holder' = p
     /\ LET base == IF intent.on THEN intent ELSE Snapshot IN
          /\ manifest' = base.m /\ lock' = base.l /\ work' = base.w /\ urec' = base.u
          /\ intent' = [base EXCEPT !.on = TRUE]
     /\ Goto(p, "recheck")
     /\ UNCHANGED <<res, lm, ll, saved, extra>>
  \/ /\ pc[p] = "recheck"
     /\ IF /\ lock[s] = ll[p][s]
           /\ s \in manifest
           /\ s \in follow
           /\ work[s] = planW[p]
          THEN /\ Goto(p, "park")
               /\ UNCHANGED <<manifest, lock, work, urec, res, lm, ll, saved, holder, intent, extra>>
          ELSE /\ Finish(p, "fail")
               /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved, extra>>
  \/ /\ pc[p] = "park"
     /\ saved' = [saved EXCEPT ![p] = urec]
     /\ urec' = NoRec
     /\ Goto(p, "move")
     /\ UNCHANGED <<manifest, lock, work, res, lm, ll, holder, intent, extra>>
  \/ /\ pc[p] = "move"
     /\ kept' = work[s]
     /\ work' = [work EXCEPT ![s] = IF planW[p] \in Edits THEN planW[p] ELSE "c2"]
     /\ wrote' = IF s \in follow THEN wrote ELSE wrote \cup {s}
     /\ Goto(p, "record")
     /\ UNCHANGED <<manifest, lock, urec, res, lm, ll, saved, holder, intent,
                    follow, planW, last, late>>
  \/ /\ pc[p] = "record"
     /\ urec' = [s |-> s, before |-> ll[p][s], after |-> "c2"]
     /\ Goto(p, "savelock")
     /\ UNCHANGED <<manifest, lock, work, res, lm, ll, saved, holder, intent, extra>>
  \/ /\ pc[p] = "savelock"
     /\ lock' = [lock EXCEPT ![s] = "c2"]
     /\ Finish(p, "ok")
     /\ UNCHANGED <<manifest, work, urec, lm, ll, saved, extra>>

(* roj add a --no-follow: the line rewritten under the lock.               *)
UnfollowStep(p, s) ==
  /\ pc[p] = "start"
  /\ holder = None /\ ~intent.on
  /\ follow' = follow \ {s}
  /\ Finish(p, "ok")
  /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved, planW, last, late, kept, wrote>>

(* A person saves an edit, up to twice, at any moment and with no lock.    *)
PersonStep(p, s) ==
  /\ pc[p] = "start"
  /\ work[s] # None
  /\ LET new == IF last = None THEN "mine" ELSE "mine2" IN
       /\ work' = [work EXCEPT ![s] = new]
       /\ last' = new
       /\ IF new = "mine" THEN UNCHANGED <<pc, res, holder, intent>> ELSE Finish(p, "ok")
  /\ late' = (\E q \in Procs : Prog[q].cmd = "refresh" /\ pc[q] \in {"park", "move"})
  /\ UNCHANGED <<manifest, lock, urec, lm, ll, saved, follow, planW, kept, wrote>>

----------------------------------------------------------------------------
Step(p) ==
  /\ pc[p] # "done"
  \* The older commands leave the refresh's and the person's variables alone.
  /\ Prog[p].cmd \in {"add", "update", "undo", "remove"} => UNCHANGED extra
  /\ CASE Prog[p].cmd = "add"    -> AddStep(p, Prog[p].s)
       [] Prog[p].cmd = "update" -> UpdateStep(p, Prog[p].s)
       [] Prog[p].cmd = "undo"   -> UndoStep(p)
       [] Prog[p].cmd = "remove" -> RemoveStep(p, Prog[p].s)
       [] Prog[p].cmd = "refresh" -> RefreshStep(p, Prog[p].s)
       [] Prog[p].cmd = "unfollow" -> UnfollowStep(p, Prog[p].s)
       [] Prog[p].cmd = "person" -> PersonStep(p, Prog[p].s)

(* A kill between two steps.  The OS releases a killed process's file     *)
(* lock; its files stay as they are; in Fixed its intent record stays.     *)
Kill(p) ==
  /\ Crash
  /\ pc[p] \notin {"start", "done"}
  /\ pc' = [pc EXCEPT ![p] = "done"]
  /\ res' = [res EXCEPT ![p] = "crashed"]
  /\ holder' = IF holder = p THEN None ELSE holder
  /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved, intent, extra>>

(* A person may stop editing, or never start.                              *)
NoEdit(p) ==
  /\ Prog[p].cmd = "person" /\ pc[p] = "start"
  /\ Finish(p, "ok")
  /\ UNCHANGED <<manifest, lock, work, urec, lm, ll, saved, extra>>

(* Fixed only: the next Roj command (any command, at any moment)          *)
(* takes the lock and rolls back an intent a killed process left.          *)
Recover ==
  /\ Fixed /\ holder = None /\ intent.on
  /\ manifest' = intent.m /\ lock' = intent.l /\ work' = intent.w /\ urec' = intent.u
  /\ intent' = NoIntent
  /\ UNCHANGED <<pc, res, lm, ll, saved, holder, extra>>

Done == \A p \in Procs : pc[p] = "done"

Next == /\ UNCHANGED scenario
        /\ \/ \E p \in Procs : Step(p) \/ Kill(p) \/ NoEdit(p)
           \/ Recover
           \/ (Done /\ (~Fixed \/ intent = NoIntent) /\ UNCHANGED vars)

Spec == Init /\ [][Next]_vars

----------------------------------------------------------------------------
(* The state the code derives for a skill (state.rs:83 `derive`).          *)
StateOf(s) ==
  IF work[s] = None
    THEN IF s \in manifest \/ lock[s] # None THEN "missing" ELSE "absent"
  ELSE IF s \notin manifest THEN "unmanaged"
  ELSE IF lock[s] = None THEN "missing"
  ELSE IF work[s] \in Edits THEN "edited"
  ELSE IF work[s] # lock[s] THEN "behind"
  ELSE "current"

(* INVARIANT NoBrokenSkill: once every command has ended (and, in the     *)
(* fixed design, any leftover intent was rolled back), no skill is left    *)
(* unmanaged, missing or behind by Roj's own writes.  Rules out: lost      *)
(* registrations, lock lines without a working copy, a working copy newer  *)
(* than its lock line.                                                     *)
NoBrokenSkill ==
  (Done /\ intent = NoIntent) => \A s \in Skills : StateOf(s) \in {"current", "edited", "absent"}

(* INVARIANT AddSticks: an add that reported success is still registered   *)
(* when everything ends, unless a remove of the same skill also succeeded. *)
AddSticks ==
  (Done /\ intent = NoIntent) =>
    \A p \in Procs :
      (Prog[p].cmd = "add" /\ res[p] = "ok"
       /\ ~\E q \in Procs : Prog[q].cmd = "remove" /\ Prog[q].s = Prog[p].s /\ res[q] = "ok")
        => (Prog[p].s \in manifest /\ lock[Prog[p].s] # None)

(* INVARIANT UndoStillPossible: after an update that reported success, and *)
(* with no later command meant to change that skill, its undo record still *)
(* matches the lock, so `roj update --undo` can restore the last state      *)
(* (flows.md 7.5).  Only meaningful in models where no other process       *)
(* touches the updated skill.                                              *)
UndoStillPossible ==
  (Done /\ intent = NoIntent) =>
    \A p \in Procs :
      (Prog[p].cmd \in {"update", "refresh"} /\ res[p] = "ok"
       /\ ~\E q \in Procs : q # p /\ Prog[q].s = Prog[p].s) =>
        (urec # NoRec /\ lock[urec.s] = urec.after)

(* INVARIANT UndoKeepsBefore: the copy a refresh put in its undo record is  *)
(* the commit the record says it restores.                                 *)
UndoKeepsBefore ==
  (Done /\ intent = NoIntent /\ urec # NoRec /\ kept \in Commits) => kept = urec.before

(* INVARIANT OnlyFollowed: no refresh wrote a source that was not         *)
(* followed at the moment it wrote.                                        *)
OnlyFollowed == wrote = {}

(* INVARIANT EditKept: the person's latest edit is still the working copy, *)
(* or, only when it was saved after a refresh's last look, is what that    *)
(* refresh put in its undo record.                                         *)
EditKept ==
  (Done /\ intent = NoIntent /\ last # None) =>
    (work["a"] = last \/ (late /\ kept = last))

(* A skill registered at the start is still registered when everything      *)
(* ends, unless a remove of it succeeded.                                  *)
KeepsRegistered ==
  \A s \in InitReg :
    \/ \E p \in Procs : Prog[p].cmd = "remove" /\ Prog[p].s = s /\ res[p] = "ok"
    \/ s \in manifest /\ lock[s] # None

(* What a command that reported success saved still stands, unless another *)
(* command of the same skill succeeded too.                                *)
SavedStands ==
  \A p \in Procs :
    LET s == Prog[p].s IN
    (res[p] = "ok" /\ ~\E q \in Procs \ {p} : Prog[q].cmd # "person" /\ Prog[q].s = s /\ res[q] = "ok") =>
      CASE Prog[p].cmd = "add"      -> s \in manifest /\ lock[s] = "c1"
        [] Prog[p].cmd \in {"update", "refresh"} -> lock[s] = "c2"
        [] Prog[p].cmd = "undo"     -> lock[s] = "c1"
        [] Prog[p].cmd = "remove"   -> s \notin manifest /\ lock[s] = None /\ work[s] = None
        [] Prog[p].cmd = "unfollow" -> s \notin follow
        [] Prog[p].cmd = "person"   -> TRUE

(* The rule, judged once every command has ended and any command killed    *)
(* part-way was rolled back.                                               *)
R5 ==
  (Done /\ intent = NoIntent) =>
    NoBrokenSkill /\ KeepsRegistered /\ SavedStands

\* Reachability probes (run as *.probe-*.cfg): each must be VIOLATED in the fixed model,
\* which shows it still reaches both commands succeeding and a kill mid-command.
BothOk == ~(\A p \in Procs : res[p] = "ok")
NeverKilledMidway == ~(\E p \in Procs : res[p] = "crashed" /\ intent.on)
NeverRefreshed == ~(\E p \in Procs : Prog[p].cmd = "refresh" /\ res[p] = "ok")
NeverEditedLate == ~(late /\ res["p1"] = "ok")
TypeOK ==
  /\ follow \subseteq Skills
  /\ manifest \subseteq Skills
  /\ lock \in [Skills -> Val]
  /\ work \in [Skills -> Val]
  /\ res \in [Procs -> {"run", "ok", "fail", "crashed"}]
=============================================================================
