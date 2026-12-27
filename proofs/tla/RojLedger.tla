----------------------------- MODULE RojLedger -----------------------------
(***************************************************************************)
(* R1: a run that was stopped or done never opens again, whatever other   *)
(* command is running.                                                     *)
(*                                                                         *)
(* Roj's run ledger, as the code builds it:                                *)
(*   crates/roj-core/src/ledger.rs           (states, save = write_atomic) *)
(*   crates/roj-core/src/commands/ledger.rs  (revise, approve, step,       *)
(*                                            state, end_run_ledger)       *)
(*   crates/roj-core/src/commands/check.rs   (roj check)                   *)
(*   crates/roj-core/src/commands/done.rs    (roj done)                    *)
(*   crates/roj-core/src/commands/run.rs     (roj run gate and record)     *)
(*                                                                         *)
(* Every ledger command changes the file under its own lock: it reads the  *)
(* file again there, applies its rules to that copy and saves it. roj      *)
(* check holds no lock while the project's checks run (minutes for a test  *)
(* suite) and records their result on the file as it is by then.           *)
(*                                                                         *)
(* The plan has two steps. Step 1 is a verify step with checks; step 2     *)
(* acts outside the machine (needs its own yes). A step's content is "x"   *)
(* or "y": a revise can change an unstarted step's content.                *)
(*                                                                         *)
(* FIX = TRUE is the shipped code. FIX = FALSE is the code before the fix: *)
(* each command loaded the whole file, checked its rules on that copy and  *)
(* saved the whole copy back with no lock, so another command's save in    *)
(* between was overwritten. The fix: (1) every save re-reads and checks    *)
(* again under a lock; (2) roj ledger approve takes the revision the       *)
(* person saw (--rev N) and refuses any other; (3) roj done ends the       *)
(* ledger before it writes the journal line; (4) an approved run can be    *)
(* stopped.                                                                *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets, TLC

CONSTANTS Procs,    \* processes that run roj ledger commands: "chat", maybe "bg"
          BgCmds,   \* commands the second process ("bg") may run
          FIX,      \* FALSE = before the fix, TRUE = shipped
          CRASH,    \* TRUE lets roj done stop part-way (a crash or a kill)
          MaxRev    \* plan revisions the model explores (2 = one revise)

Steps     == {1, 2}
Outside   == {2}
HasChecks == {1}
Contents  == {"x", "y"}
None      == "none"

NextStates(s) == CASE s = "planned"  -> {"approved", "stopped"}
                   [] s = "approved" -> IF FIX THEN {"running", "stopped"} ELSE {"running"}
                   [] s = "running"  -> {"checking", "stopped"}
                   [] s = "checking" -> {"done", "running", "stopped"}
                   [] OTHER          -> {}
Closed(s)   == s \in {"done", "stopped"}
Finished(x) == x \in {"done", "skipped"}

VARIABLES
  file,        \* the ledger on disk
  pc,          \* each process: "idle", a command in flight, or "crashed"
  local,       \* each process's loaded copy
  fresh,       \* TRUE while nobody saved since this process loaded
  arg,         \* the command's argument
  shown,       \* ghost: the plan the skill last showed the person
  saidYes,     \* ghost: plans (step contents) the person said yes to
  yesRev,      \* ghost: revision of the plan the person last said yes to
  saidStepYes, \* ghost: <<step, content>> pairs the person said yes to
  stepYesRev,  \* ghost: revision shown when the step yes was given
  executed,    \* ghost: <<step, content>> outside steps a tool actually ran
  started,     \* ghost: content each step had when the agent started it
  everClosed,  \* ghost: the ledger was once done or stopped
  journal,     \* the journal's latest outcome for this run; "started" also stands for no
               \* line yet, which roj done --wiki accepts in the profile that made the plan
  lost         \* ghost: a save started from a stale copy

vars == <<file, pc, local, fresh, arg, shown, saidYes, yesRev, saidStepYes,
          stepYesRev, executed, started, everClosed, journal, lost>>
ghosts == <<shown, saidYes, yesRev, saidStepYes, stepYesRev, executed, started>>

Plan  == [Steps -> Contents]
App   == [n : {0, 1, 2}, rev : 1..MaxRev, plan : Plan]
SSt   == {"planned", "running", "done", "failed", "skipped"}
RunSt == {"planned", "approved", "running", "checking", "done", "stopped"}
LedgerT == [st : RunSt, rev : 1..MaxRev, c : Plan, ss : [Steps -> SSt],
            sr : [Steps -> 1..MaxRev], apps : SUBSET App]

Max(S) == CHOOSE m \in S : \A k \in S : k <= m
Min(S) == CHOOSE m \in S : \A k \in S : m <= k

RunApproved(L)     == \E a \in L.apps : a.n = 0
StepApproved(L, n) == \E a \in L.apps : a.n = n
\* step_without_yes (ledger.rs:212): first step changed after the newest run yes; 0 = none.
StepWithoutYes(L) ==
  IF ~RunApproved(L) THEN 0
  ELSE LET said == Max({a.rev : a \in {b \in L.apps : b.n = 0}})
           late == {i \in Steps : L.sr[i] > said}
       IN IF late = {} THEN 0 ELSE Min(late)
\* require_outside_yes (commands/ledger.rs:100)
RequireYes(L, n) ==
  /\ LET m == StepWithoutYes(L) IN m = 0 \/ m > n
  /\ n \in Outside => StepApproved(L, n)
\* revise: steps 1..Started cannot change (commands/ledger.rs:275)
Started(L) == IF \A i \in Steps : L.ss[i] = "planned" THEN 0
              ELSE Max({i \in Steps : L.ss[i] # "planned"})

Init ==
  /\ file = [st |-> "planned", rev |-> 1, c |-> [i \in Steps |-> "x"],
             ss |-> [i \in Steps |-> "planned"], sr |-> [i \in Steps |-> 1],
             apps |-> {}]
  /\ pc = [p \in Procs |-> "idle"]
  /\ local = [p \in Procs |-> file]
  /\ fresh = [p \in Procs |-> TRUE]
  /\ arg = [p \in Procs |-> None]
  /\ shown = [rev |-> 0, c |-> [i \in Steps |-> "x"]]   \* rev 0: nothing shown yet
  /\ saidYes = {}
  /\ yesRev = 0
  /\ saidStepYes = {}
  /\ stepYesRev = 0
  /\ executed = {}
  /\ started = [i \in Steps |-> None]
  /\ everClosed = FALSE
  /\ journal = "started"
  /\ lost = FALSE

May(p, cmd) == p = "chat" \/ cmd \in BgCmds

\* The copy a save starts from: before the fix, the copy loaded at the start of
\* the command; as shipped, the file as it is now, re-read under a lock.
Base(p) == IF FIX THEN file ELSE local[p]

\* A command starts: it loads the file.
Start(p, cmd, a) ==
  /\ pc[p] = "idle" /\ May(p, cmd)
  /\ pc' = [pc EXCEPT ![p] = cmd]
  /\ local' = IF FIX THEN local ELSE [local EXCEPT ![p] = file]
  /\ fresh' = IF FIX THEN fresh ELSE [fresh EXCEPT ![p] = TRUE]
  /\ arg' = [arg EXCEPT ![p] = a]
  /\ UNCHANGED <<file, ghosts, everClosed, journal, lost>>

\* A command's save: the whole copy goes back to disk.
Save(p, L) ==
  /\ file' = L
  /\ lost' = (lost \/ (~fresh[p] /\ ~FIX))
  /\ fresh' = IF FIX THEN fresh ELSE [q \in Procs |-> IF q = p THEN fresh[p] ELSE FALSE]
  /\ everClosed' = (everClosed \/ Closed(L.st))

Finish(p) == /\ pc' = [pc EXCEPT ![p] = "idle"]
             /\ arg' = [arg EXCEPT ![p] = None]

\* A refused command writes nothing.
Refuse(p) == /\ Finish(p)
             /\ UNCHANGED <<file, local, fresh, ghosts, everClosed, journal, lost>>

-----------------------------------------------------------------------------
(* roj ledger revise: change unstarted step n to content c.                 *)
ReviseOk(L, n, c) == ~Closed(L.st) /\ L.rev < MaxRev /\ n > Started(L) /\ c # L.c[n]
Revised(L, n, c) ==
  LET nc == [L.c EXCEPT ![n] = c]
  IN [L EXCEPT !.rev = L.rev + 1, !.c = nc, !.sr = [L.sr EXCEPT ![n] = L.rev + 1],
               !.apps = {a \in L.apps : a.n = 0 \/ nc[a.n] = L.c[a.n]}]
ReviseSave(p) ==
  /\ pc[p] = "revise"
  /\ LET L == Base(p) IN
       IF ReviseOk(L, arg[p][1], arg[p][2])
       THEN /\ Save(p, Revised(L, arg[p][1], arg[p][2])) /\ Finish(p)
            /\ UNCHANGED <<local, ghosts, journal>>
       ELSE Refuse(p)

(* roj ledger approve <id>: the run's yes. The agent runs it only after the  *)
(* person said yes to a plan it showed; arg is that plan's revision, which   *)
(* only the fixed code passes to the engine (--rev).                         *)
ApproveRunSave(p) ==
  /\ pc[p] = "approve"
  /\ LET L == Base(p)
         renewing == RunApproved(L) /\ StepWithoutYes(L) # 0
     IN IF \/ Closed(L.st)
           \/ RunApproved(L) /\ ~renewing
           \/ L.st # "planned" /\ ~renewing
           \/ FIX /\ L.rev # arg[p]
        THEN Refuse(p)
        ELSE /\ Save(p, [L EXCEPT !.apps = L.apps \cup {[n |-> 0, rev |-> L.rev, plan |-> L.c]},
                                  !.st = IF renewing THEN L.st ELSE "approved"])
             /\ Finish(p)
             /\ UNCHANGED <<local, ghosts, journal>>

(* roj ledger approve <id> --step 2: the outside step's own yes.            *)
ApproveStepSave(p) ==
  /\ pc[p] = "approveStep"
  /\ LET L == Base(p) IN
       IF Closed(L.st) \/ StepApproved(L, 2) \/ (FIX /\ L.rev # arg[p])
       THEN Refuse(p)
       ELSE /\ Save(p, [L EXCEPT !.apps = L.apps \cup {[n |-> 2, rev |-> L.rev, plan |-> L.c]}])
            /\ Finish(p)
            /\ UNCHANGED <<local, ghosts, journal>>

(* roj ledger step <id> <n> --state running|done (commands/ledger.rs:349).   *)
StepOk(L, n, to) ==
  /\ L.st \in {"running", "checking"}
  /\ to = "running" => \A m \in Steps : m < n => Finished(L.ss[m])
  /\ RequireYes(L, n)
StepSave(p) ==
  /\ pc[p] = "step"
  /\ LET L == Base(p)
         n == arg[p][1]
         to == arg[p][2]
     IN IF StepOk(L, n, to)
        THEN /\ Save(p, [L EXCEPT !.ss = [L.ss EXCEPT ![n] = to]])
             /\ Finish(p)
             \* The agent starts the work of the step as its copy says it is.
             /\ started' = IF to = "running" /\ started[n] = None
                           THEN [started EXCEPT ![n] = L.c[n]] ELSE started
             /\ UNCHANGED <<local, shown, saidYes, yesRev, saidStepYes, stepYesRev,
                            executed, journal>>
        ELSE Refuse(p)

(* roj ledger state <id> --to s (move_state, commands/ledger.rs:426).        *)
MoveOk(L, to) ==
  /\ to # "approved" /\ to \in NextStates(L.st)
  /\ to = "checking" => \A n \in Steps \ HasChecks : Finished(L.ss[n])
  /\ to = "done" => \A n \in Steps : Finished(L.ss[n])
StateSave(p) ==
  /\ pc[p] = "state"
  /\ LET L == Base(p) IN
       IF MoveOk(L, arg[p])
       THEN /\ Save(p, [L EXCEPT !.st = arg[p]]) /\ Finish(p)
            /\ UNCHANGED <<local, ghosts, journal>>
       ELSE Refuse(p)

(* roj check --run <id>: loads the ledger and checks the yes (check.rs:38-47),*)
(* runs the checks, then records on the copy it loaded (check.rs:136-185):   *)
(* a pass marks step 1 done, a failure marks it failed and stops the run.    *)
CheckStartOk(L) == L.st \in {"running", "checking"} /\ RequireYes(L, 1)
CheckBegin(p) ==
  /\ pc[p] = "check"
  /\ IF CheckStartOk(Base(p))
     THEN /\ pc' = [pc EXCEPT ![p] = "checkRun"]
          /\ UNCHANGED <<file, local, fresh, arg, ghosts, everClosed, journal, lost>>
     ELSE Refuse(p)
CheckSave(p) ==
  /\ pc[p] = "checkRun"
  /\ LET L == Base(p)
         pass == arg[p]
         L2 == IF pass THEN [L EXCEPT !.ss = [L.ss EXCEPT ![1] = "done"]]
               ELSE [L EXCEPT !.ss = [L.ss EXCEPT ![1] = "failed"],
                              !.st = IF L.st \in {"running", "checking"} THEN "stopped" ELSE L.st]
     IN IF FIX /\ ~CheckStartOk(L)
        \* Proposed: the run changed while the checks ran; keep the proof only.
        THEN Refuse(p)
        ELSE /\ Save(p, L2) /\ Finish(p)
             /\ UNCHANGED <<local, ghosts, journal>>

(* roj run --run <id> --step 2 <outside tool>: the gate reads the ledger     *)
(* (run.rs:222-271), the tool acts, then record() loads the ledger again and  *)
(* saves the step's proof (run.rs:405-416).                                   *)
GateOk(L) ==
  /\ ~Closed(L.st) /\ L.st # "planned" /\ RunApproved(L)
  /\ LET m == StepWithoutYes(L) IN m = 0 \/ m > 2
  /\ StepApproved(L, 2)
RunTool(p) ==
  /\ pc[p] = "run"
  /\ IF GateOk(file)       \* run.rs:94-101 reads the ledger just before the tool starts
     THEN /\ executed' = executed \cup {<<2, file.c[2]>>}
          /\ pc' = [pc EXCEPT ![p] = "record"]
          /\ local' = IF FIX THEN local ELSE [local EXCEPT ![p] = file]  \* record() loads again
          /\ fresh' = IF FIX THEN fresh ELSE [fresh EXCEPT ![p] = TRUE]
          /\ UNCHANGED <<file, arg, shown, saidYes, yesRev, saidStepYes, stepYesRev,
                         started, everClosed, journal, lost>>
     ELSE Refuse(p)
RecordSave(p) ==
  /\ pc[p] = "record"
  /\ Save(p, Base(p)) /\ Finish(p)          \* the proof text is not modelled
  /\ UNCHANGED <<local, ghosts, journal>>

(* roj done --run <id> --outcome o (done.rs). As built: check the              *)
(* ledger move, write the journal line, then load the ledger again and save.  *)
(* Proposed: end the ledger first (same lock), then the journal line.         *)
EndTo(o) == IF o = "done" THEN "done" ELSE "stopped"
EndOk(L, o) == L.st = EndTo(o) \/ MoveOk(L, EndTo(o))
DoneCheck(p) ==
  /\ pc[p] = "done"
  /\ IF EndOk(file, arg[p])
     THEN /\ pc' = [pc EXCEPT ![p] = IF FIX THEN "doneLedger" ELSE "doneJournal"]
          /\ UNCHANGED <<file, local, fresh, arg, ghosts, everClosed, journal, lost>>
     ELSE Refuse(p)
DoneJournal(p) ==
  /\ pc[p] = "doneJournal"
  /\ journal' = arg[p]
  /\ IF FIX
     THEN Finish(p) /\ UNCHANGED <<local, fresh>>
     ELSE /\ pc' = [pc EXCEPT ![p] = "doneLedger"]
          /\ local' = [local EXCEPT ![p] = file]
          /\ fresh' = [fresh EXCEPT ![p] = TRUE]
          /\ UNCHANGED arg
  /\ UNCHANGED <<file, ghosts, everClosed, lost>>
DoneLedger(p) ==
  /\ pc[p] = "doneLedger"
  /\ LET L == Base(p)
         to == EndTo(arg[p])
     IN IF L.st = to
        THEN /\ pc' = [pc EXCEPT ![p] = IF FIX THEN "doneJournal" ELSE "idle"]
             /\ arg' = IF FIX THEN arg ELSE [arg EXCEPT ![p] = None]
             /\ UNCHANGED <<file, local, fresh, ghosts, everClosed, journal, lost>>
        ELSE IF MoveOk(L, to)
        THEN /\ Save(p, [L EXCEPT !.st = to])
             /\ pc' = [pc EXCEPT ![p] = IF FIX THEN "doneJournal" ELSE "idle"]
             /\ arg' = IF FIX THEN arg ELSE [arg EXCEPT ![p] = None]
             /\ UNCHANGED <<local, ghosts, journal>>
        ELSE Refuse(p)   \* before the fix the journal line was already written

Crash(p) ==
  /\ CRASH /\ pc[p] \in {"doneJournal", "doneLedger"}
  /\ pc' = [pc EXCEPT ![p] = "crashed"]
  /\ UNCHANGED <<file, local, fresh, arg, ghosts, everClosed, journal, lost>>

-----------------------------------------------------------------------------
(* The person and the skill in the chat.                                     *)
Show ==   \* the skill runs roj ledger show and prints the plan
  /\ shown' = [rev |-> file.rev, c |-> file.c]
  /\ UNCHANGED <<file, pc, local, fresh, arg, saidYes, yesRev, saidStepYes,
                 stepYesRev, executed, started, everClosed, journal, lost>>
SayYes == \* the person says go to the plan shown
  /\ shown.rev # 0
  /\ saidYes' = saidYes \cup {shown.c}
  /\ yesRev' = shown.rev
  /\ UNCHANGED <<file, pc, local, fresh, arg, shown, saidStepYes, stepYesRev,
                 executed, started, everClosed, journal, lost>>
SayStepYes == \* the person says yes to step 2 by name, as shown
  /\ shown.rev # 0
  /\ saidStepYes' = saidStepYes \cup {<<2, shown.c[2]>>}
  /\ stepYesRev' = shown.rev
  /\ UNCHANGED <<file, pc, local, fresh, arg, shown, saidYes, yesRev,
                 executed, started, everClosed, journal, lost>>

Next ==
  \/ Show \/ SayYes \/ SayStepYes
  \/ \E p \in Procs :
       \/ \E n \in Steps, c \in Contents : Start(p, "revise", <<n, c>>)
       \/ yesRev # 0 /\ Start(p, "approve", yesRev)
       \/ stepYesRev # 0 /\ Start(p, "approveStep", stepYesRev)
       \/ \E n \in Steps, to \in {"running", "done"} : Start(p, "step", <<n, to>>)
       \/ \E to \in {"running", "checking", "done", "stopped"} : Start(p, "state", to)
       \/ \E pass \in BOOLEAN : Start(p, "check", pass)
       \/ Start(p, "run", None)
       \/ \E o \in {"done", "dropped"} : Start(p, "done", o)
       \/ ReviseSave(p) \/ ApproveRunSave(p) \/ ApproveStepSave(p) \/ StepSave(p)
       \/ StateSave(p) \/ CheckBegin(p) \/ CheckSave(p) \/ RunTool(p) \/ RecordSave(p)
       \/ DoneCheck(p) \/ DoneJournal(p) \/ DoneLedger(p) \/ Crash(p)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Invariants: each names the bad state it rules out.                        *)

TypeOK == file \in LedgerT

\* Bad state: a save started from a copy older than the file, so another
\* command's change was silently thrown away (a lost update).
NoLostUpdate == ~lost

\* Bad state: a run that ended (done or stopped) is open again. The run-state
\* table gives done and stopped no moves.
R1 == everClosed => Closed(file.st)

ClosedStaysClosed == R1

\* Bad state: the ledger says done while a step is unfinished.
DoneMeansFinished == file.st = "done" => \A n \in Steps : Finished(file.ss[n])

\* Bad state: the ledger holds a yes for a plan the person never said yes to.
YesIsForSeenPlan ==
  \A a \in file.apps :
    /\ a.n = 0 => a.plan \in saidYes
    /\ a.n = 2 => <<2, a.plan[2]>> \in saidStepYes

\* Bad state: an outside tool acted for a step content the person never
\* said yes to.
OutsideActedOnlyWithYes ==
  \A e \in executed : e \in saidStepYes /\ \E P \in saidYes : P[e[1]] = e[2]

\* Bad state: the ledger's text of a step changed after the agent started it,
\* so the ledger no longer says what was done.
StartedStepUnchanged ==
  \A n \in Steps : started[n] # None => file.c[n] = started[n]

\* Bad state: the journal says the run ended one way and the ledger, with no
\* roj done in flight, says otherwise.
NoDoneInFlight == \A p \in Procs : pc[p] \notin {"done", "doneJournal", "doneLedger"}
JournalAgrees ==
  NoDoneInFlight =>
    /\ journal = "done" => file.st = "done"
    /\ journal = "dropped" => file.st = "stopped"

\* Bad state: the person says stop and the run cannot be stopped in one move
\* (roj ledger state --to stopped, or roj done --outcome dropped).
StopIsOneMove == ~Closed(file.st) => MoveOk(file, "stopped")

\* Bad move: the run state changes along a move the table does not allow.
RunMovesFollowTable == [][file'.st = file.st \/ file'.st \in NextStates(file.st)]_file
\* Reachability checks (expected to be violated: they show the fixed model still
\* lets a run finish and an outside tool run).
NeverDone == file.st # "done"
NeverRanOutside == executed = {}
=============================================================================
