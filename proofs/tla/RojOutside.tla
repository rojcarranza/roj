----------------------------- MODULE RojOutside -----------------------------
(***************************************************************************)
(* The wait of whatever acts outside the computer, as a state machine: one  *)
(* run's plan and its changes, the two yeses, a stop, the tools and their   *)
(* marks, and the three commands that act on a plan's step: roj run,        *)
(* roj check and roj ledger step. Covers, in crates/roj-core/src:           *)
(*   tool.rs            (all_tools, keep_outside_marks, find_tool)          *)
(*   ledger.rs          (step_without_yes, step_approved, step_is, update)  *)
(*   commands/ledger.rs (parse_plan, revise, approve, step, state)          *)
(*   commands/run.rs    (may_start, pick_step, require_yes)                 *)
(*   commands/check.rs  (open_ledger, marked_tools_wait, still_planned)     *)
(*   commands/mcp.rs    (a call from an app with no terminal)               *)
(*                                                                          *)
(* The rule, R2 of docs/ARCHITECTURE.md, chapter 16: a tool marked as       *)
(* acting outside the computer, or a step the plan marks so, starts only    *)
(* after a yes to the plan as it stands.                                    *)
(* As the documents have it, that yes is two (flows.md, 5): one to the plan *)
(* and one to the step. "As it stands" means at the moment of the start:    *)
(* the steps up to this one are those the person said yes to, not changed   *)
(* since, not even back and forth, and the run is not stopped.              *)
(*                                                                          *)
(* Every change of the run's file is one step here, because it is made      *)
(* under the file's lock (RojLedger checks that). What takes time is split: *)
(* roj run looks at the yes, copies the script and starts it, and roj check *)
(* starts one command after another.                                        *)
(*                                                                          *)
(* FIX is the set of repairs in force, so each can be taken out alone. {}   *)
(* is the code of version 0.2.1, which broke the rule in four ways, and     *)
(* {"again", "marks", "names", "checks"} is the code now:                   *)
(*   "again": the plan is looked at again under the file's lock, held until *)
(*            the tool or the check has started;                            *)
(*   "marks": the mark of one entry counts for every entry of that tool, so *)
(*            a project's file cannot hide the machine's mark;              *)
(*   "names": the plan keeps a tool's full name, and a yes counts for that  *)
(*            tool only;                                                    *)
(*   "checks": a check that starts a marked tool makes its step an outside  *)
(*            step, and starts only under a step that lists it.             *)
(*                                                                          *)
(* Not here, so not checked:                                                *)
(*   roj wiki update (wiki_copy.rs), which starts the wiki's tool, marked   *)
(*            or not, with no plan and so no yes, as ADR-0049 decided;      *)
(*   a [checks] command in roj.toml changed after the yes: the plan keeps   *)
(*            the check's name, not its command;                            *)
(*   a marked tool a check reaches through a script or a shell;             *)
(*   how a mark is read and written: lookup.rs (a lookup's tool is marked), *)
(*            manifest.rs, commands/tool.rs and commands/add.rs. Here a     *)
(*            tool simply has a mark, or gets one;                          *)
(*   whether two entries are one program: "hidden" takes that as told, and  *)
(*            tool.rs (same_program) decides it.                            *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS FIX,      \* which of "again", "marks", "names" and "checks" the code has
          MaxRev,   \* plan revisions (3 = changed, and changed back)
          MaxCmds,  \* roj run and roj check commands under way at once
          Marks     \* how a tool can be marked: "no", "seen" (on the entry a command finds
                    \* first) or "hidden" (only on another entry). With "marks" in FIX the
                    \* last two are one case, so the quick configs leave "seen" out.

\* The program x and a collection's tool pack/x: two tools with one short name.
Tools == {"x", "pack/x"}

\* A step as the agent writes it: its job, the tool as typed and the plan's own mark.
\* The step without a tool is done by the project's checks; `prog` is the tool a check starts.
Typed(job, name, out) == [job |-> job, name |-> name, out |-> out, prog |-> "none"]
Checked(job, prog) == [job |-> job, name |-> "none", out |-> FALSE, prog |-> prog]
Layouts == { <<Typed("send", "x", FALSE)>>,
             <<Typed("send", "x", TRUE)>>,
             <<Typed("send", "pack/x", FALSE)>>,
             <<Typed("verify", "none", TRUE)>>,
             <<Checked("verify", "x")>>,
             <<Typed("verify", "none", FALSE), Typed("send", "x", FALSE)>>,
             <<Typed("draft", "none", FALSE), Typed("send", "x", FALSE)>> }

VARIABLES
  file,      \* the run's file: state, revision, steps and the revision the run's yes covers
  mark,      \* for each tool, one of Marks
  program,   \* the program x is registered; until then x is short for pack/x
  cmds,      \* roj run and roj check commands that looked at the plan and have not ended
  started,   \* what the last step of this spec started, or nothing
  hist,      \* ghost: the plan at each revision, as the person was shown it
  yesPlan,   \* ghost: revisions of the plan the person said yes to
  yesStep    \* ghost: <<revision, step>> for each yes to a step

vars == <<file, mark, program, cmds, started, hist, yesPlan, yesStep>>
ghosts == <<hist, yesPlan, yesStep>>

Nothing == [tool |-> "none", n |-> 0, prog |-> "none"]
Ix(L)   == 1..Len(L.steps)

-----------------------------------------------------------------------------
\* The mark as all_tools gives it to every command.
Outside(t) == mark[t] = "seen" \/ ("marks" \in FIX /\ mark[t] = "hidden")

\* find_tool: a full name first, else the one tool with that short name.
Means(name) == IF name = "x" /\ ~program THEN "pack/x" ELSE name

\* starts_marked: a program has a mark only where an entry for it is registered.
Marked(prog) == prog = "x" /\ program /\ Outside("x")

\* parse_plan. `name` is what the file keeps, `tool` what the name stood for when it was planned.
Planned(s, rev) ==
  [job  |-> s.job,
   name |-> IF "names" \in FIX THEN Means(s.name) ELSE s.name,
   tool |-> Means(s.name),
   prog |-> s.prog,
   out  |-> \/ s.out \/ (s.name # "none" /\ Outside(Means(s.name)))
            \/ ("checks" \in FIX /\ Marked(s.prog)),
   rev  |-> rev, ok |-> FALSE, begun |-> FALSE]
\* What the person is shown of a step and says yes to.
Shown(s) == [job |-> s.job, tool |-> s.tool, out |-> s.out, prog |-> s.prog]
ShownPlan(steps) == [i \in 1..Len(steps) |-> Shown(steps[i])]

Init ==
  /\ mark \in [Tools -> Marks]
  /\ program \in BOOLEAN
  /\ \E L \in Layouts :
       file = [st |-> "planned", rev |-> 1, yes |-> 0,
               steps |-> [i \in 1..Len(L) |-> Planned(L[i], 1)]]
  /\ cmds = {} /\ started = Nothing
  /\ hist = <<ShownPlan(file.steps)>> /\ yesPlan = {} /\ yesStep = {}

-----------------------------------------------------------------------------
\* step_without_yes: the first step changed after the run's yes; 0 = none.
StepWithoutYes(L) ==
  LET late == {i \in Ix(L) : L.steps[i].rev > L.yes}
  IN IF L.yes = 0 \/ late = {} THEN 0 ELSE CHOOSE i \in late : \A k \in late : i <= k
Covered(L, n) == LET m == StepWithoutYes(L) IN m = 0 \/ m > n
\* require_outside_yes, which roj ledger step and roj check ask.
StepMay(L, n) == Covered(L, n) /\ (L.steps[n].out => L.steps[n].ok)

\* pick_step: the steps a call of tool t can belong to. Naming the step or not gives one of them.
Exact(L, t) == {n \in Ix(L) : L.steps[n].name = t}
Short(L)    == {n \in Ix(L) : L.steps[n].name = "x"}
Uses(L, t) ==
  IF "names" \in FIX THEN (IF Exact(L, t) # {} THEN Exact(L, t) ELSE Short(L))
  ELSE Exact(L, t) \cup Short(L)

\* may_start: whether tool t may start for step n (0 = the plan has no step for it).
RunMay(L, t, n, route) ==
  /\ n \in Uses(L, t) \/ (n = 0 /\ Uses(L, t) = {})
  /\ (Outside(t) \/ (n # 0 /\ L.steps[n].out)) =>
       /\ route = "terminal" /\ n # 0
       /\ L.st \in {"approved", "running"} /\ L.yes # 0
       /\ Covered(L, n)
       /\ "names" \in FIX => L.steps[n].name = t
       /\ L.steps[n].out /\ L.steps[n].ok

\* open_ledger, then require_outside_yes.
CheckMay(L, n) == L.st = "running" /\ n \in Ix(L) /\ StepMay(L, n)
\* marked_tools_wait, for a check that starts prog, under step n or (0) without a run.
MarkedWaits(L, n, prog) ==
  "checks" \in FIX /\ Marked(prog) => n # 0 /\ L.steps[n].prog = prog /\ L.steps[n].out

-----------------------------------------------------------------------------
(* The person: a yes to the plan or to a step, as shown to them now. It is  *)
(* modelled only where there is one left to give.                           *)
PlanWantsYes(L) == \/ L.yes = 0 /\ L.st = "planned"
                   \/ L.yes # 0 /\ L.st # "stopped" /\ StepWithoutYes(L) # 0
SayPlanYes ==
  /\ PlanWantsYes(file) /\ file.rev \notin yesPlan
  /\ yesPlan' = yesPlan \cup {file.rev}
  /\ started' = Nothing /\ UNCHANGED <<file, mark, program, cmds, hist, yesStep>>
SayStepYes(n) ==
  /\ file.st # "stopped" /\ n \in Ix(file) /\ file.steps[n].out /\ ~file.steps[n].ok
  /\ <<file.rev, n>> \notin yesStep
  /\ yesStep' = yesStep \cup {<<file.rev, n>>}
  /\ started' = Nothing /\ UNCHANGED <<file, mark, program, cmds, hist, yesPlan>>

(* roj ledger approve --rev r: the agent gives it only after a yes to       *)
(* revision r, and the program refuses any other revision. With             *)
(* --by-setting nobody was asked, and a plan that acts outside is refused.  *)
ApprovePlan(r, setting) ==
  /\ IF setting THEN \A i \in Ix(file) : ~file.steps[i].out ELSE r \in yesPlan
  /\ PlanWantsYes(file) /\ file.rev = r
  /\ file' = [file EXCEPT !.yes = r, !.st = IF file.yes = 0 THEN "approved" ELSE file.st]
  /\ started' = Nothing /\ UNCHANGED <<mark, program, cmds, ghosts>>
ApproveStep(r, n) ==
  /\ <<r, n>> \in yesStep /\ file.st # "stopped" /\ file.rev = r
  /\ n \in Ix(file) /\ file.steps[n].out /\ ~file.steps[n].ok
  /\ file' = [file EXCEPT !.steps[n].ok = TRUE]
  /\ started' = Nothing /\ UNCHANGED <<mark, program, cmds, ghosts>>

(* roj ledger revise: a step that did not change keeps its revision and its *)
(* yes, and steps that have begun must stay as they are.                    *)
SamePlan(a, b) == a.job = b.job /\ a.name = b.name /\ a.prog = b.prog /\ a.out = b.out
Revise(L) ==
  LET new == [i \in 1..Len(L) |-> Planned(L[i], file.rev + 1)]
      kept(i) == i \in Ix(file) /\ SamePlan(new[i], file.steps[i])
      steps == [i \in 1..Len(L) |-> IF kept(i) THEN file.steps[i] ELSE new[i]]
  IN /\ file.st # "stopped" /\ file.rev < MaxRev
     /\ \A i \in Ix(file) : file.steps[i].begun => i \in 1..Len(L) /\ kept(i)
     /\ file' = [file EXCEPT !.rev = file.rev + 1, !.steps = steps]
     \* The person is shown the plan with each name as it stands now.
     /\ hist' = Append(hist, ShownPlan(new))
     /\ started' = Nothing /\ UNCHANGED <<mark, program, cmds, yesPlan, yesStep>>

(* roj ledger state: to running once approved, and to stopped at any time.  *)
(* A run that is done takes no command either, as one that is stopped.      *)
Move(to) ==
  /\ \/ to = "running" /\ file.st = "approved"
     \/ to = "stopped" /\ file.st # "stopped"
  /\ file' = [file EXCEPT !.st = to]
  /\ started' = Nothing /\ UNCHANGED <<mark, program, cmds, ghosts>>

(* roj tool add: the program x appears, and pack/x keeps its own name. A    *)
(* check under way that starts x has read the tools already; not covered.   *)
Register ==
  /\ ~program /\ program' = TRUE
  /\ \A c \in cmds : c.prog = "none"
  /\ started' = Nothing /\ UNCHANGED <<file, mark, cmds, ghosts>>
(* The person marks a tool after the plan was made. A command under way has *)
(* read the marks already; that gap is not covered.                         *)
MarkLater(t) ==
  /\ cmds = {} /\ mark[t] = "no"
  /\ \E m \in Marks \ {"no"} : mark' = [mark EXCEPT ![t] = m]
  /\ started' = Nothing /\ UNCHANGED <<file, program, cmds, ghosts>>

-----------------------------------------------------------------------------
(* The commands that start something. `was` is the step as the command read *)
(* it. A tool that is not registered does not run.                          *)
LookRun(t, n, route) ==
  /\ Cardinality(cmds) < MaxCmds
  /\ t = "x" => program
  /\ RunMay(file, t, n, route)
  /\ cmds' = cmds \cup {[does |-> "run", tool |-> t, n |-> n, route |-> route, was |-> Nothing,
                         prog |-> "none"]}
  /\ started' = Nothing /\ UNCHANGED <<file, mark, program, ghosts>>
StartRun(c, n) ==
  /\ c \in cmds /\ c.does = "run"
  /\ IF "again" \in FIX THEN RunMay(file, c.tool, n, c.route) ELSE n = c.n
  /\ cmds' = cmds \ {c}
  /\ started' = [tool |-> c.tool, n |-> n, prog |-> "none"]
  /\ UNCHANGED <<file, mark, program, ghosts>>

\* The person or the agent can name a check that step n does not list, so prog is any.
LookCheck(n, prog) ==
  /\ Cardinality(cmds) < MaxCmds
  /\ CheckMay(file, n) /\ MarkedWaits(file, n, prog)
  /\ cmds' = cmds \cup {[does |-> "check", tool |-> "none", n |-> n, route |-> "terminal",
                         was |-> file.steps[n], prog |-> prog]}
  /\ started' = Nothing /\ UNCHANGED <<file, mark, program, ghosts>>
\* still_planned: only a step that acts outside, as the command read it or as it is now, is held.
StepIs(L, c) == c.n \in Ix(L) /\ [L.steps[c.n] EXCEPT !.begun = c.was.begun, !.ok = c.was.ok] = c.was
CheckGoesOn(L, c) ==
  (c.was.out \/ (c.n \in Ix(L) /\ L.steps[c.n].out)) => CheckMay(L, c.n) /\ StepIs(L, c)
\* The command stays: it may start another check.
StartCheck(c) ==
  /\ c \in cmds /\ c.does = "check"
  /\ "again" \in FIX => CheckGoesOn(file, c)
  /\ c.was.out \/ (c.n \in Ix(file) /\ file.steps[c.n].out) \/ c.prog # "none"
  /\ started' = [tool |-> "none", n |-> c.n, prog |-> c.prog]
  /\ UNCHANGED <<file, mark, program, cmds, ghosts>>
\* roj check without a run: no plan, so only a check that starts nothing marked.
CheckAlone(prog) ==
  /\ MarkedWaits(file, 0, prog)
  /\ started' = [tool |-> "none", n |-> 0, prog |-> prog]
  /\ UNCHANGED <<file, mark, program, cmds, ghosts>>
End(c) ==
  /\ c \in cmds /\ cmds' = cmds \ {c}
  /\ started' = Nothing /\ UNCHANGED <<file, mark, program, ghosts>>

(* roj ledger step n --state running: look and save under one lock.         *)
StartStep(n) ==
  /\ file.st = "running" /\ n \in Ix(file) /\ ~file.steps[n].begun
  /\ StepMay(file, n)
  /\ file' = [file EXCEPT !.steps[n].begun = TRUE]
  /\ started' = [tool |-> "none", n |-> n, prog |-> "none"]
  /\ UNCHANGED <<mark, program, cmds, ghosts>>

Next ==
  \/ SayPlanYes \/ Register \/ CheckAlone("x")
  \/ \E n \in 1..2 : \/ SayStepYes(n) \/ StartStep(n)
                    \/ \E prog \in {"none", "x"} : LookCheck(n, prog)
  \/ \E r \in 1..MaxRev : (\E s \in BOOLEAN : ApprovePlan(r, s)) \/ \E n \in 1..2 : ApproveStep(r, n)
  \/ \E L \in Layouts : Revise(L)
  \/ \E to \in {"running", "stopped"} : Move(to)
  \/ \E t \in Tools : MarkLater(t) \/ \E n \in 0..2, route \in {"terminal", "mcp"} : LookRun(t, n, route)
  \/ \E c \in cmds : StartCheck(c) \/ End(c) \/ \E n \in 0..2 : StartRun(c, n)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* The rule, asked about what the last step started. A start changes        *)
(* neither the plan nor a yes, so the file is still as it was at the start. *)

Now == ShownPlan(file.steps)
\* A yes counts only for steps that have not changed since it was given, not even back and
\* forth: `Same(r, n, from)` says steps from..n are the same at every revision since r.
Same(r, n, from) == \A k \in r..file.rev : /\ Len(hist[k]) >= n
                                            /\ \A i \in from..n : hist[k][i] = hist[file.rev][i]
ActsOutside(s) ==
  \/ s.tool # "none" /\ mark[s.tool] # "no"
  \/ s.prog # "none" /\ program /\ mark[s.prog] # "no"
  \/ s.n \in Ix(file) /\ hist[file.rev][s.n].out
YesAsItStands(s) ==
  /\ file.st # "stopped" /\ s.n \in Ix(file)
  /\ s.tool # "none" => hist[file.rev][s.n].tool = s.tool
  /\ s.prog # "none" /\ program /\ mark[s.prog] # "no" => hist[file.rev][s.n].prog = s.prog
  /\ \E r \in yesPlan : Same(r, s.n, 1)
  /\ \E r \in 1..file.rev : <<r, s.n>> \in yesStep /\ Same(r, s.n, s.n)

\* Rule R2 of docs/ARCHITECTURE.md, chapter 16, which scripts/proofs.sh checks under this name.
R2 == started # Nothing /\ ActsOutside(started) => YesAsItStands(started)

TypeOK ==
  /\ file.st \in {"planned", "approved", "running", "stopped"}
  /\ \A t \in Tools : mark[t] \in Marks
  /\ file.rev \in 1..MaxRev /\ file.yes \in 0..file.rev /\ Len(hist) = file.rev
  /\ Cardinality(cmds) <= MaxCmds
  /\ started = Nothing \/ (started.tool \in Tools \cup {"none"} /\ started.n \in 0..2
                          /\ started.prog \in {"none", "x"})

(* Probes: orders the fixed form must still reach, so each must be violated. *)
NeverStartsOutside  == ~(started.tool = "x" /\ mark["x"] = "hidden" /\ file.rev = 2)
NeverStartsPlanMark ==
  ~(started.tool = "pack/x" /\ mark["pack/x"] = "no" /\ started.n # 0 /\ Now[started.n].out)
NeverChecksMarked   == ~(started.prog = "x" /\ program /\ mark["x"] = "hidden")
NeverChecksOutside  ==
  ~(started.tool = "none" /\ started.n \in Ix(file) /\ Now[started.n].out /\ cmds # {})
=============================================================================
