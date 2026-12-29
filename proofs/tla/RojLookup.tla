----------------------------- MODULE RojLookup -----------------------------
(***************************************************************************)
(* The search of the person's wiki for a known fix (ADR-0046), as a state   *)
(* machine: the run and step states, the two yeses, the page text kept and  *)
(* cleared, the verdict (hit, miss, skipped), plan revisions, stop, failed  *)
(* checks and the MCP route. Covers, in crates/roj-core/src:                *)
(*   lookup.rs              (ending, verdict_in)                            *)
(*   ledger.rs              (next, enter, keeps_output, step_is, update)    *)
(*   commands/ledger.rs     (revise, approve, step, state, end_run_ledger)  *)
(*   commands/run.rs        (require_yes, search_under_way, record)         *)
(*   commands/check.rs      (not_a_search, roj check)                       *)
(*   commands/done.rs, journal.rs (record_lookup)                           *)
(*                                                                          *)
(* RojLedger covers the run's file under two writers, for a plan that never *)
(* changes its jobs, with no proof text. Its result is used here: every     *)
(* change of the file happens under the file's lock, so one save is one     *)
(* step. What takes time stays split: a tool still running, a check still   *)
(* running, and the journal word written after the file.                    *)
(*                                                                          *)
(* The rules, from the person's words and the project's documents:          *)
(*  R1  The search never starts before a yes to the plan and a yes to the   *)
(*      search, both given to them as they stand now.                       *)
(*  R2  An app with no terminal (roj mcp) never starts the search.          *)
(*  R3  Page text is on disk only while the search is running; no later     *)
(*      answer, ending, stop or kill leaves any behind.                     *)
(*  R4  A search that ended says how: done with hit or miss, or skipped.    *)
(*  R5  Once a run is recorded as ended, the journal's word is the one in   *)
(*      the run's file.                                                     *)
(*  R6  A search that ended or was skipped does not start again.            *)
(*  R7  A later step starts only after the search ended or was skipped, and *)
(*      only with a yes to the plan that holds it, the page's fix included. *)
(*  R8  An ended run never changes again, and an open one stops in one move.*)
(*  R9  A done run has no search left open.                                 *)
(*  R10 Changing the plan never takes away or replaces a started step.      *)
(*                                                                          *)
(* FIX = FALSE is the code of version 1.3.0, in which seven orders broke a  *)
(* rule. FIX = TRUE is the code now: (1) roj run asks for the yeses of any  *)
(* step marked as acting outside, however its tool is registered; (2) it    *)
(* starts the search only while the search step is running; (3) an ended    *)
(* search is not opened again; (4) roj check refuses a search step; (5) roj *)
(* done writes the word the run's file holds; (6) a save first removes what *)
(* a killed save left beside the run's file.                                *)
(*                                                                          *)
(* The bounded walk in crates/roj-core/src/commands/known_fix_waits.rs      *)
(* runs the code itself against rules 1 to 6, one command at a time. It     *)
(* has no kill inside a save, which is part of rule 3: the tests in         *)
(* crates/roj/tests/cli/lookup_orders.rs hold that part.                    *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS FIX,          \* FALSE = version 1.3.0, TRUE = the code now
          MaxRev,       \* plan revisions (3 = the plan changes twice)
          MaxCalls,     \* different tool calls still running at once
          Marked,       \* TRUE: the tool stays registered as outside or named by a lookup
          Kills,        \* where a command may be killed: "save", "journal"
          Reopen,       \* TRUE: a step command may move an ended search back
          CheckSearch,  \* TRUE: roj check may name a check for the search step
          Together      \* TRUE: two step commands for the search may overlap

\* W the wiki search, D plain work, A apply the page's fix, V the project's checks.
Layouts == { <<"W", "D", "V">>, <<"D", "W", "V">>, <<"W", "A", "V">>, <<"D", "V">> }
First   == <<"W", "D", "V">>

RunSt   == {"planned", "approved", "running", "checking", "done", "stopped"}
StepSt  == {"planned", "running", "done", "failed", "skipped"}
Words   == {"hit", "miss", "skipped"}
\* What a step's proof holds: nothing, page text, a verdict with titles and links, a check's
\* output, or a note the agent typed.
Proofs  == {"none", "page", "check", "note"} \cup Words

VARIABLES
  file,      \* the run's file: state, revision, steps, and the revision the run's yes covers
  journal,   \* the journal's word for this run
  over,      \* roj done has written the run's end to the journal
  calls,     \* tool calls still running, each with the step it was started for
  checking,  \* a roj check still running, or none
  pend,      \* words saved in the file and not yet in the journal
  marked,    \* roj.toml marks the wiki tool as acting outside
  left,      \* a killed save left a copy with page text beside the file
  hist,      \* ghost: the plan at each revision
  yesPlan,   \* ghost: revisions of the plan the person said yes to
  yesSearch  \* ghost: revisions at which the person said yes to the search

vars == <<file, journal, over, calls, checking, pend, marked, left, hist, yesPlan, yesSearch>>

NoCheck == [n |-> 0, job |-> "-", rev |-> 0]

NextStates(s) == CASE s = "planned"  -> {"approved", "stopped"}
                   [] s = "approved" -> {"running", "stopped"}
                   [] s = "running"  -> {"checking", "stopped"}
                   [] s = "checking" -> {"done", "running", "stopped"}
                   [] OTHER          -> {}
Closed(s)   == s \in {"done", "stopped"}
Finished(x) == x \in {"done", "skipped"}
Ix(L)       == 1..Len(L.steps)
Max0(S)     == IF S = {} THEN 0 ELSE CHOOSE m \in S : \A k \in S : k <= m

NewStep(job, rev) == [job |-> job, st |-> "planned", rev |-> rev, ok |-> FALSE, proof |-> "none"]

\* roj done needs no journal line of the run: where there is none it writes the first one, in the
\* profile that made the plan.
InitRun ==
  /\ file = [st |-> "planned", rev |-> 1, yes |-> 0,
             steps |-> [i \in 1..Len(First) |-> NewStep(First[i], 1)]]
  /\ journal = "none" /\ over = FALSE
  /\ calls = {} /\ checking = NoCheck /\ pend = {}
  /\ marked = TRUE /\ left = FALSE
  /\ hist = [r \in 1..MaxRev |-> IF r = 1 THEN First ELSE <<>>]
Init == InitRun /\ yesPlan = {} /\ yesSearch = {}

ghosts == <<hist, yesPlan, yesSearch>>

-----------------------------------------------------------------------------
\* step_without_yes: the first step changed after the run's yes; 0 = none.
StepWithoutYes(L) ==
  LET late == {i \in Ix(L) : L.steps[i].rev > L.yes}
  IN IF L.yes = 0 \/ late = {} THEN 0 ELSE CHOOSE i \in late : \A k \in late : i <= k
\* require_outside_yes (commands/ledger.rs). Only the search acts outside in this plan.
RequireYes(L, n) ==
  /\ LET m == StepWithoutYes(L) IN m = 0 \/ m > n
  /\ L.steps[n].job = "W" => L.steps[n].ok

\* A yes to the plan at revision r is recorded only when one is missing.
ApprovePlanOk(L, r) ==
  /\ ~Closed(L.st) /\ L.rev = r
  /\ \/ L.yes = 0 /\ L.st = "planned"
     \/ L.yes # 0 /\ StepWithoutYes(L) # 0

\* Ledger::enter: closing the run drops the text of a search that has not finished.
Enter(L, to) ==
  [L EXCEPT !.st = to,
            !.steps = IF Closed(to)
                      THEN [i \in Ix(L) |->
                              IF L.steps[i].job = "W" /\ ~Finished(L.steps[i].st)
                              THEN [L.steps[i] EXCEPT !.proof = "none"] ELSE L.steps[i]]
                      ELSE L.steps]

\* One save of the run's file, which sweeps what a killed save left.
Save(L) == /\ file' = L
           /\ left' = IF FIX THEN FALSE ELSE left

SetStep(L, n, s, p) == [L EXCEPT !.steps[n].st = s, !.steps[n].proof = p]

-----------------------------------------------------------------------------
(* The person. A yes is modelled only where there is one left to give.      *)
SayPlanYes ==
  /\ file.rev \notin yesPlan /\ ApprovePlanOk(file, file.rev)
  /\ yesPlan' = yesPlan \cup {file.rev}
  /\ UNCHANGED <<file, journal, over, calls, checking, pend, marked, left, hist, yesSearch>>
SaySearchYes ==
  /\ file.rev \notin yesSearch /\ ~Closed(file.st)
  /\ \E i \in Ix(file) : file.steps[i].job = "W" /\ ~file.steps[i].ok
  /\ yesSearch' = yesSearch \cup {file.rev}
  /\ UNCHANGED <<file, journal, over, calls, checking, pend, marked, left, hist, yesPlan>>
\* The person takes the lookup out of roj.toml; the tool was registered without --outside.
DropLookup ==
  /\ ~Marked /\ marked
  /\ marked' = FALSE
  /\ UNCHANGED <<file, journal, over, calls, checking, pend, left, ghosts>>

-----------------------------------------------------------------------------
(* roj ledger approve --rev r: the agent gives it only after a yes to       *)
(* revision r, and the program refuses any other revision.                  *)
ApprovePlan(r) ==
  /\ r \in yesPlan /\ ApprovePlanOk(file, r)
  /\ Save([file EXCEPT !.yes = r, !.st = IF file.yes = 0 THEN "approved" ELSE file.st])
  /\ UNCHANGED <<journal, over, calls, checking, pend, marked, ghosts>>

(* roj ledger approve --rev r --step n: the search's own yes.               *)
ApproveSearch(r, n) ==
  /\ r \in yesSearch /\ ~Closed(file.st) /\ file.rev = r
  /\ n \in Ix(file) /\ file.steps[n].job = "W" /\ ~file.steps[n].ok
  /\ Save([file EXCEPT !.steps[n].ok = TRUE])
  /\ UNCHANGED <<journal, over, calls, checking, pend, marked, ghosts>>

(* roj ledger revise: steps up to the last one that left planned must stay. *)
(* A step that did not change keeps its revision and its yes. Proof stays   *)
(* with the place in the plan, as the code keeps it.                        *)
Started(L) == Max0({i \in Ix(L) : L.steps[i].st # "planned"})
ReviseOk(L, new) ==
  /\ ~Closed(L.st)
  /\ Len(new) >= Started(L)
  /\ \A i \in 1..Started(L) : new[i] = L.steps[i].job
Revised(L, new) ==
  [L EXCEPT
     !.rev = L.rev + 1,
     !.steps = [i \in 1..Len(new) |->
        IF i > Len(L.steps) THEN NewStep(new[i], L.rev + 1)
        ELSE IF new[i] = L.steps[i].job THEN L.steps[i]
        ELSE [NewStep(new[i], L.rev + 1) EXCEPT !.proof = L.steps[i].proof]]]
Revise(new) ==
  /\ file.rev < MaxRev /\ ReviseOk(file, new)
  /\ Save(Revised(file, new))
  /\ hist' = [hist EXCEPT ![file.rev + 1] = new]
  /\ UNCHANGED <<journal, over, calls, checking, pend, marked, yesPlan, yesSearch>>

(* roj ledger step n --state to [--lookup word] [--proof text].             *)
StepOk(L, n, to) ==
  /\ L.st \in {"running", "checking"}
  /\ to = "running" => \A m \in 1..(n - 1) : Finished(L.steps[m].st)
  /\ to \in {"running", "done"} => RequireYes(L, n)
\* An ended search takes the same word again and nothing else.
KeepsEnded(L, n, to, word) ==
  FIX /\ Finished(L.steps[n].st) => to = L.steps[n].st /\ word = L.steps[n].proof
\* lookup::ending. word is "none" where the command gives no verdict.
SearchStep(n, to, word, noted) ==
  /\ n \in Ix(file) /\ file.steps[n].job = "W"
  /\ StepOk(file, n, to)
  /\ KeepsEnded(file, n, to, word)
  /\ ~Together => pend = {}
  /\ ~Reopen => ~(Finished(file.steps[n].st) /\ ~Finished(to))
  /\ CASE to = "done"    -> word \in {"hit", "miss"}
       [] to = "skipped" -> word = "skipped"
       [] OTHER          -> word = "none"
  /\ Save(SetStep(file, n, to,
                  IF word # "none" THEN word
                  ELSE IF noted THEN "note"
                  ELSE IF to = "running" THEN file.steps[n].proof ELSE "none"))
  /\ pend' = IF word # "none" THEN pend \cup {word} ELSE pend
  /\ UNCHANGED <<journal, over, calls, checking, marked, ghosts>>
\* Back to planned and failed are left out for the other steps: no rule turns on them.
OtherStep(n, to) ==
  /\ to \in {"running", "done", "skipped"}
  /\ n \in Ix(file) /\ file.steps[n].job # "W"
  /\ StepOk(file, n, to)
  /\ Save(SetStep(file, n, to, file.steps[n].proof))
  /\ UNCHANGED <<journal, over, calls, checking, pend, marked, ghosts>>

(* The step command's second save: the word goes to the journal.            *)
WriteWord(w) ==
  /\ w \in pend
  /\ pend' = pend \ {w}
  /\ journal' = w
  /\ UNCHANGED <<file, over, calls, checking, marked, left, ghosts>>

(* roj ledger state --to s.                                                 *)
MoveOk(L, to) ==
  /\ to # "approved" /\ to \in NextStates(L.st)
  /\ to = "checking" => \A i \in Ix(L) : L.steps[i].job # "V" => Finished(L.steps[i].st)
  /\ to = "done"     => \A i \in Ix(L) : Finished(L.steps[i].st)
Move(to) ==
  /\ MoveOk(file, to)
  /\ Save(Enter(file, to))
  /\ UNCHANGED <<journal, over, calls, checking, pend, marked, ghosts>>

(* roj done: ends the file first, then writes the run's end to the journal. *)
(* The two saves are one step here; RojLedger checks a kill between them.   *)
\* The word the file holds, which roj done writes to the journal.
FileWord(L) == LET ends == {i \in Ix(L) : L.steps[i].job = "W" /\ Finished(L.steps[i].st)}
               IN IF ends = {} THEN "none" ELSE L.steps[Max0(ends)].proof
DoneCmd(to) ==
  /\ ~over
  /\ file.st = to \/ MoveOk(file, to)
  /\ Save(IF file.st = to THEN file ELSE Enter(file, to))
  /\ over' = TRUE
  /\ journal' = IF FIX THEN FileWord(file) ELSE journal
  /\ UNCHANGED <<calls, checking, pend, marked, ghosts>>

(* roj run --run id --step n <wiki tool>, from a terminal or through        *)
(* roj mcp. require_yes runs only when the tool counts as outside.          *)
AsksYes == marked \/ FIX
GateOpen(L, n, route) ==
  /\ n \in Ix(L) /\ L.steps[n].job = "W"
  /\ AsksYes =>
       /\ route # "mcp"
       /\ ~Closed(L.st) /\ L.st # "planned" /\ L.yes # 0
       /\ RequireYes(L, n)
  /\ FIX => L.steps[n].st = "running"
CallOf(L, n) == [n |-> n, job |-> L.steps[n].job, rev |-> L.steps[n].rev]
StartTool(n, route) ==
  /\ GateOpen(file, n, route)
  /\ Cardinality(calls \cup {CallOf(file, n)}) <= MaxCalls
  /\ calls' = calls \cup {CallOf(file, n)}
  /\ UNCHANGED <<file, journal, over, checking, pend, marked, left, ghosts>>

(* The tool ended and roj run keeps its output, if the run is open, the     *)
(* step is still the one it was started for and the search is running.      *)
\* `again` leaves an equal call running, so the set stands for any number of equal calls.
StepIs(L, c) == c.n \in Ix(L) /\ L.steps[c.n].job = c.job /\ L.steps[c.n].rev = c.rev
Keeps(L, c)  == ~Closed(L.st) /\ StepIs(L, c) /\ L.steps[c.n].st = "running"
EndTool(c, again) ==
  /\ c \in calls
  /\ calls' = IF again THEN calls ELSE calls \ {c}
  /\ IF Keeps(file, c) THEN Save([file EXCEPT !.steps[c.n].proof = "page"])
     ELSE UNCHANGED <<file, left>>
  /\ UNCHANGED <<journal, over, checking, pend, marked, ghosts>>

(* roj check --run id --step n: reads the yes, runs the checks, then writes *)
(* the result on the file as it is by then.                                 *)
CheckOk(L, n) ==
  /\ L.st \in {"running", "checking"}
  /\ n \in Ix(L)
  /\ L.steps[n].job = "W" => CheckSearch /\ ~FIX
  /\ RequireYes(L, n)
StartCheck(n) ==
  /\ checking = NoCheck /\ CheckOk(file, n)
  /\ checking' = CallOf(file, n)
  /\ UNCHANGED <<file, journal, over, calls, pend, marked, left, ghosts>>
\* A step with no checks of its own keeps its state after a named check passes.
Checked(L, n, res) ==
  LET K == [L EXCEPT !.steps[n].proof = "check"]
  IN CASE res = "pass" -> IF L.steps[n].job = "V" THEN [K EXCEPT !.steps[n].st = "done"] ELSE K
       [] res = "fail" -> LET F == [K EXCEPT !.steps[n].st = "failed"]
                          IN IF L.st \in {"running", "checking"} THEN Enter(F, "stopped") ELSE F
       [] OTHER        -> K      \* interrupted
EndCheck(res) ==
  /\ checking # NoCheck
  /\ checking' = NoCheck
  /\ IF ~Closed(file.st) /\ StepIs(file, checking) /\ RequireYes(file, checking.n)
     THEN Save(Checked(file, checking.n, res))
     ELSE UNCHANGED <<file, left>>
  /\ UNCHANGED <<journal, over, calls, pend, marked, ghosts>>

-----------------------------------------------------------------------------
(* Kills. A roj run or roj check killed before it saves leaves what a       *)
(* command never given leaves, so it needs no step here; two kills do more. *)
\* After the file's save and before the journal's: the word is lost.
KillBeforeJournal(w) ==
  /\ "journal" \in Kills /\ w \in pend
  /\ pend' = pend \ {w}
  /\ UNCHANGED <<file, journal, over, calls, checking, marked, left, ghosts>>
\* Between writing the new copy beside the file and renaming it over the file.
KillInSave ==
  /\ "save" \in Kills /\ ~left
  /\ \/ \E c \in calls : Keeps(file, c)
     \/ \E i \in Ix(file) : file.steps[i].proof = "page"
  /\ left' = TRUE
  /\ UNCHANGED <<file, journal, over, calls, checking, pend, marked, ghosts>>

Next ==
  \/ SayPlanYes \/ SaySearchYes \/ DropLookup
  \/ \E r \in 1..MaxRev : ApprovePlan(r) \/ \E n \in 1..3 : ApproveSearch(r, n)
  \/ \E new \in Layouts : Revise(new)
  \/ \E n \in 1..3, to \in StepSt :
       \/ OtherStep(n, to)
       \/ \E word \in Words \cup {"none"}, noted \in BOOLEAN : SearchStep(n, to, word, noted)
  \/ \E w \in Words : WriteWord(w) \/ KillBeforeJournal(w)
  \/ \E to \in RunSt : Move(to)
  \/ \E to \in {"done", "stopped"} : DoneCmd(to)
  \/ \E n \in 1..3, route \in {"terminal", "mcp"} : StartTool(n, route)
  \/ \E c \in calls, again \in BOOLEAN : EndTool(c, again)
  \/ \E n \in 1..3 : StartCheck(n)
  \/ \E res \in {"pass", "fail", "interrupted"} : EndCheck(res)
  \/ KillInSave

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* The rules. The first ones are on every state in which the program would  *)
(* accept a start, so they need no record of the starts themselves.         *)

TypeOK ==
  /\ file.st \in RunSt /\ file.rev \in 1..MaxRev /\ file.yes \in 0..MaxRev
  /\ \A i \in Ix(file) : /\ file.steps[i].st \in StepSt /\ file.steps[i].proof \in Proofs
                         /\ file.steps[i].rev \in 1..file.rev /\ file.steps[i].job = hist[file.rev][i]
  /\ journal \in Words \cup {"none"} /\ pend \subseteq Words

Now == [i \in Ix(file) |-> file.steps[i].job]
\* A yes counts only for steps that have not changed since it was given, not even back and
\* forth: `Same(r, n, from)` says steps from..n are the same at every revision since r.
Same(r, n, from) == \A k \in r..file.rev : /\ Len(hist[k]) >= n
                                            /\ \A i \in from..n : hist[k][i] = Now[i]
SaidPlan(n)   == \E r \in yesPlan : Same(r, n, 1)
SaidSearch(n) == \E r \in yesSearch : Same(r, n, n)

R1_BothYeses ==
  \A n \in Ix(file), route \in {"terminal", "mcp"} :
     GateOpen(file, n, route) => SaidPlan(n) /\ SaidSearch(n) /\ ~Closed(file.st)
R2_NeverFromMcp == \A n \in Ix(file) : ~GateOpen(file, n, "mcp")

SearchRuns(L) == ~Closed(L.st) /\ \E i \in Ix(L) : L.steps[i].job = "W" /\ L.steps[i].st = "running"
R3_PageTextOnlyWhileSearching ==
  /\ \A i \in Ix(file) : file.steps[i].proof = "page" =>
        ~Closed(file.st) /\ file.steps[i].job = "W" /\ file.steps[i].st = "running"
  /\ left => SearchRuns(file)

\* Rule R3 of docs/ARCHITECTURE.md, chapter 16, which scripts/proofs.sh checks under this name.
R3 == R3_PageTextOnlyWhileSearching

R4_AnEndedSearchSaysHow ==
  \A i \in Ix(file) : file.steps[i].job = "W" =>
     /\ file.steps[i].st = "done"    => file.steps[i].proof \in {"hit", "miss"}
     /\ file.steps[i].st = "skipped" => file.steps[i].proof = "skipped"

R5_JournalAgrees == over /\ pend = {} => journal = FileWord(file)

R6_AnEndedSearchStaysEnded ==
  \A n \in Ix(file), route \in {"terminal", "mcp"} :
     GateOpen(file, n, route) => ~Finished(file.steps[n].st)

R7_LaterStepsWait ==
  \A n \in Ix(file) : file.steps[n].job # "W" /\ StepOk(file, n, "running") =>
     /\ \A m \in 1..(n - 1) : file.steps[m].job = "W" => Finished(file.steps[m].st)
     /\ SaidPlan(n)

R8_StopIsOneMove == ~Closed(file.st) => MoveOk(file, "stopped")
R8_EndedNeverChanges == [][Closed(file.st) => file' = file]_vars
RunMovesFollowTable == [][file'.st = file.st \/ file'.st \in NextStates(file.st)]_vars

R9_DoneMeansFinished == file.st = "done" => \A i \in Ix(file) : Finished(file.steps[i].st)

R10_StartedStepsStay ==
  [][file'.rev # file.rev =>
       \A i \in Ix(file) : file.steps[i].st # "planned" =>
          i \in Ix(file') /\ file'.steps[i] = file.steps[i]]_vars

(* Probes: orders the fixed form must still reach, so each must be violated. *)
NeverHitAndDone     == ~(over /\ file.st = "done" /\ journal = "hit" /\ file.yes = 2)
NeverSkippedAndDone == ~(over /\ file.st = "done" /\ journal = "skipped" /\ yesSearch = {})
NeverLateAnswer     == ~(Closed(file.st) /\ calls # {})
NeverPageKept       == ~(\E i \in Ix(file) : file.steps[i].proof = "page")
=============================================================================
