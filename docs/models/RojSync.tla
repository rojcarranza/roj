---------------------------- MODULE RojSync ----------------------------
(***************************************************************************)
(* Roj's memory sync across two computers (crates/roj-core/src/sync.rs,   *)
(* journal.rs, notes.rs, commands/forget.rs, commands/done.rs, load.rs).  *)
(*                                                                         *)
(* Abstraction                                                             *)
(*  - One private Git repository (remote) and two clones, A and B.        *)
(*  - A file is a set of lines. Each computer appends only to its own     *)
(*    journal shard; the notes file (OPINIONS.md) is shared by both.      *)
(*  - Run X starts on B, run Y on A; X is in the project that `roj forget *)
(*    --project` targets (Target), Y is not.                               *)
(*  - Note N1 is written on A and N2 on B with `roj note`; the person may *)
(*    delete any note line by hand at any time ("edit it freely").        *)
(*  - A Git rebase of a file both sides changed may merge cleanly or      *)
(*    conflict, depending on where the lines sit; the model allows both.  *)
(*  - `roj forget` runs on A only; one Roj command at a time per computer *)
(*    (the journal lock), while the person can edit at any time.          *)
(*                                                                         *)
(* FIX = FALSE models the code as it is. FIX = TRUE models the proposed   *)
(* design: forget appends a synced rule (tombstone) instead of editing    *)
(* other computers' shards, readers and appends honour the rules, each    *)
(* computer applies them to its own shard when it syncs, a failed push    *)
(* runs a normal sync round instead of `git reset --hard`, and a notes    *)
(* conflict keeps this computer's deletions as well as its additions.     *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets, TLC

CONSTANTS FIX, MaxVer

Machines == {"A", "B"}
Runs == {"X", "Y"}
Owner == [r \in Runs |-> IF r = "X" THEN "B" ELSE "A"]
MaxSeq == [r \in Runs |-> IF r = "X" THEN 2 ELSE 1]
Lines == {<<r, s>> : r \in Runs, s \in 1..2}
Target == {"X"}
Notes == {"N1", "N2"}
NoteHome == [n \in Notes |-> IF n = "N1" THEN "A" ELSE "B"]
ForgetAt == "A"

Empty == [sh |-> [m \in Machines |-> {}], notes |-> {}, tomb |-> {}]

VARIABLES
  remote, rver,          \* the repository's main branch and its version
  fetched, fver,         \* origin/main in each clone
  head,                  \* each clone's HEAD
  base, bver,            \* the remote commit HEAD sits on (merge base)
  work,                  \* each clone's working files
  pc, attempt, pending,  \* each computer's Roj command in progress
  clk, started,          \* logical clock; when each run's first line was written
  appended,              \* ghost: every journal line ever written
  forgot,                \* ghost: forgets that completed, as <<ids removed, time>>
  added, deletedAt       \* ghost: notes written; notes the person deleted, per computer

vars == <<remote, rver, fetched, fver, head, base, bver, work, pc, attempt,
          pending, clk, started, appended, forgot, added, deletedAt>>

RunOf(l) == l[1]
SeqOf(l) == l[2]
AllLines(c) == UNION {c.sh[m] : m \in Machines}

\* A tombstone rule is the forget time t: it covers every line of a Target
\* run that started before t.
Covered(l, tomb) == \E t \in tomb : RunOf(l) \in Target /\ started[RunOf(l)] < t
Visible(c) == {l \in AllLines(c) : ~Covered(l, c.tomb)}

Init ==
  /\ remote = Empty /\ rver = 0
  /\ fetched = [m \in Machines |-> Empty] /\ fver = [m \in Machines |-> 0]
  /\ head = [m \in Machines |-> Empty]
  /\ base = [m \in Machines |-> Empty] /\ bver = [m \in Machines |-> 0]
  /\ work = [m \in Machines |-> Empty]
  /\ pc = [m \in Machines |-> "idle"]
  /\ attempt = [m \in Machines |-> 0]
  /\ pending = [m \in Machines |-> <<{}, 0>>]
  /\ clk = 1
  /\ started = [r \in Runs |-> 0]
  /\ appended = {}
  /\ forgot = {}
  /\ added = {}
  /\ deletedAt = [m \in Machines |-> {}]

(***************************************************************************)
(* Commands that run alone on a computer (each holds the journal lock).   *)
(***************************************************************************)

\* roj load: the first line of a new run.
StartRun(r) ==
  LET m == Owner[r] IN
  /\ pc[m] = "idle" /\ started[r] = 0
  /\ work' = [work EXCEPT ![m].sh[m] = @ \cup {<<r, 1>>}]
  /\ started' = [started EXCEPT ![r] = clk]
  /\ clk' = clk + 1
  /\ appended' = appended \cup {<<r, 1>>}
  /\ UNCHANGED <<remote, rver, fetched, fver, head, base, bver, pc, attempt,
                 pending, forgot, added, deletedAt>>

\* roj done / roj load --run: the next snapshot, only when this computer's
\* own shard holds the run (Journal::append reads latest_in_own).
ContinueRun(r) ==
  LET m == Owner[r]
      mine == {l \in work[m].sh[m] : RunOf(l) = r}
      top == CHOOSE l \in mine : \A k \in mine : SeqOf(k) <= SeqOf(l)
  IN
  /\ pc[m] = "idle" /\ mine # {}
  /\ SeqOf(top) < MaxSeq[r]
  /\ FIX => ~Covered(top, work[m].tomb)
  /\ work' = [work EXCEPT ![m].sh[m] = @ \cup {<<r, SeqOf(top) + 1>>}]
  /\ appended' = appended \cup {<<r, SeqOf(top) + 1>>}
  /\ UNCHANGED <<remote, rver, fetched, fver, head, base, bver, pc, attempt,
                 pending, clk, started, forgot, added, deletedAt>>

\* roj note: appends a line to OPINIONS.md in the sync clone.
NoteAdd(n) ==
  LET m == NoteHome[n] IN
  /\ pc[m] = "idle" /\ n \notin added
  /\ work' = [work EXCEPT ![m].notes = @ \cup {n}]
  /\ added' = added \cup {n}
  /\ UNCHANGED <<remote, rver, fetched, fver, head, base, bver, pc, attempt,
                 pending, clk, started, appended, forgot, deletedAt>>

\* The person deletes a note line by hand; takes no lock.
NoteDelete(m, n) ==
  /\ n \in work[m].notes /\ n \notin deletedAt[m]
  /\ work' = [work EXCEPT ![m].notes = @ \ {n}]
  /\ deletedAt' = [deletedAt EXCEPT ![m] = @ \cup {n}]
  /\ UNCHANGED <<remote, rver, fetched, fver, head, base, bver, pc, attempt,
                 pending, clk, started, appended, forgot, added>>

(***************************************************************************)
(* The sync round (sync.rs `round`): fetch, then commit and rebase under   *)
(* the lock, then push; once more if the push lost a race.                 *)
(***************************************************************************)

BeginSync(m) ==
  /\ pc[m] = "idle"
  /\ pc' = [pc EXCEPT ![m] = "fetch"]
  /\ attempt' = [attempt EXCEPT ![m] = 0]
  /\ UNCHANGED <<remote, rver, fetched, fver, head, base, bver, work, pending,
                 clk, started, appended, forgot, added, deletedAt>>

Fetch(m) ==
  /\ pc[m] \in {"fetch", "ffetch", "ffetch2"}
  /\ fetched' = [fetched EXCEPT ![m] = remote]
  /\ fver' = [fver EXCEPT ![m] = rver]
  /\ pc' = [pc EXCEPT ![m] = CASE pc[m] = "fetch" -> "rebase"
                               [] pc[m] = "ffetch" -> "frebase"
                               [] pc[m] = "ffetch2" -> "frebase2"]
  /\ UNCHANGED <<remote, rver, head, base, bver, work, attempt, pending, clk,
                 started, appended, forgot, added, deletedAt>>

\* What `git commit` takes: this computer's shard, the notes (and the rules).
Commit(m) ==
  [head[m] EXCEPT !.sh[m] = work[m].sh[m], !.notes = work[m].notes,
                  !.tomb = IF FIX THEN work[m].tomb ELSE head[m].tomb]

\* Line-set three-way merge Git can reach when the changes do not touch.
SetMerge(b, o, t) == (b \cap o \cap t) \cup (o \ b) \cup (t \ b)
Both(b, o, t) == o # b /\ t # b /\ o # t

\* The files of a content, for a per-file merge.
MergeContent(b, o, t) ==
  [sh |-> [k \in Machines |-> SetMerge(b.sh[k], o.sh[k], t.sh[k])],
   notes |-> SetMerge(b.notes, o.notes, t.notes),
   tomb |-> o.tomb \cup t.tomb]

AnyBoth(b, o, t) ==
  \/ \E k \in Machines : Both(b.sh[k], o.sh[k], t.sh[k])
  \/ Both(b.notes, o.notes, t.notes)

\* sync.rs take_remote_shard: reset to the remote, add back what this computer
\* added since the merge base (its shard lines and note lines).
TakeRemote(m, mine) ==
  LET b == base[m]
      t == fetched[m]
      shardAdded == mine.sh[m] \ b.sh[m]
      notesAdded == mine.notes \ b.notes
  IN [t EXCEPT !.sh[m] = @ \cup shardAdded, !.notes = @ \cup notesAdded]

\* The proposed notes merge on a conflict: this computer's deletions count too.
FixedMerge(m, mine) ==
  LET b == base[m]
      t == fetched[m]
  IN [sh |-> [k \in Machines |-> IF k = m THEN mine.sh[m] ELSE t.sh[k]],
      notes |-> (t.notes \ (b.notes \ mine.notes)) \cup (mine.notes \ b.notes),
      tomb |-> mine.tomb \cup t.tomb]

\* Under FIX each computer applies every rule to its own shard.
ApplyRules(m, c) ==
  IF FIX THEN [c EXCEPT !.sh[m] = {l \in @ : ~Covered(l, c.tomb)}] ELSE c

Rebase(m, from, next) ==
  LET c == Commit(m) IN
  /\ pc[m] = from
  /\ \/ /\ (fver[m] = 0 \/ fver[m] = bver[m])      \* nothing new upstream
        /\ LET r == ApplyRules(m, c) IN
           /\ head' = [head EXCEPT ![m] = r]
           /\ work' = [work EXCEPT ![m] = r]
        /\ UNCHANGED <<base, bver>>
     \/ /\ fver[m] # 0 /\ fver[m] # bver[m]
        /\ \/ /\ ~AnyBoth(base[m], c, fetched[m])           \* clean
              /\ LET r == ApplyRules(m, MergeContent(base[m], c, fetched[m])) IN
                 /\ head' = [head EXCEPT ![m] = r]
                 /\ work' = [work EXCEPT ![m] = r]
           \/ /\ AnyBoth(base[m], c, fetched[m])            \* both changed a file
              /\ \/ LET r == ApplyRules(m, MergeContent(base[m], c, fetched[m])) IN
                    /\ head' = [head EXCEPT ![m] = r]      \* Git merged it
                    /\ work' = [work EXCEPT ![m] = r]
                 \/ LET r == ApplyRules(m, IF FIX THEN FixedMerge(m, c)
                                           ELSE TakeRemote(m, c)) IN
                    /\ head' = [head EXCEPT ![m] = r]      \* Git conflicted
                    /\ work' = [work EXCEPT ![m] = r]
        /\ base' = [base EXCEPT ![m] = fetched[m]]
        /\ bver' = [bver EXCEPT ![m] = fver[m]]
  /\ pc' = [pc EXCEPT ![m] = next]
  /\ UNCHANGED <<remote, rver, fetched, fver, attempt, pending, clk, started,
                 appended, forgot, added, deletedAt>>

\* git push HEAD:main. Accepted when main has not moved past our base.
PushOK(m) ==
  \/ /\ head[m] = base[m]
     /\ UNCHANGED <<remote, rver, fetched, fver, base, bver>>
  \/ /\ head[m] # base[m] /\ bver[m] = rver
     /\ remote' = head[m] /\ rver' = rver + 1
     /\ base' = [base EXCEPT ![m] = head[m]] /\ bver' = [bver EXCEPT ![m] = rver + 1]
     /\ fetched' = [fetched EXCEPT ![m] = head[m]] /\ fver' = [fver EXCEPT ![m] = rver + 1]
Rejected(m) == head[m] # base[m] /\ bver[m] # rver

SyncPush(m) ==
  /\ pc[m] = "push"
  /\ \/ /\ PushOK(m)
        /\ pc' = [pc EXCEPT ![m] = "idle"]
        /\ UNCHANGED attempt
     \/ /\ Rejected(m)
        /\ pc' = [pc EXCEPT ![m] = IF attempt[m] = 0 THEN "fetch" ELSE "idle"]
        /\ attempt' = [attempt EXCEPT ![m] = 1]
        /\ UNCHANGED <<remote, rver, fetched, fver, base, bver>>
  /\ UNCHANGED <<head, work, pending, clk, started, appended, forgot, added, deletedAt>>

(***************************************************************************)
(* roj forget --project on a sync profile (sync.rs forget_everywhere): the *)
(* lock is held throughout; a full round first, then pick, rewrite every   *)
(* shard, commit `journal/`, push; on rejection fetch, reset --hard, retry *)
(* once.                                                                   *)
(***************************************************************************)

BeginForget ==
  /\ pc[ForgetAt] = "idle"
  /\ ~\E f \in forgot : TRUE
  /\ pc' = [pc EXCEPT ![ForgetAt] = "ffetch"]
  /\ attempt' = [attempt EXCEPT ![ForgetAt] = 0]
  /\ UNCHANGED <<remote, rver, fetched, fver, head, base, bver, work, pending,
                 clk, started, appended, forgot, added, deletedAt>>

ForgetRoundPush ==
  LET m == ForgetAt IN
  /\ pc[m] = "fpush"
  /\ \/ /\ PushOK(m)
        /\ pc' = [pc EXCEPT ![m] = "fpick"]
        /\ attempt' = [attempt EXCEPT ![m] = 0]
     \/ /\ Rejected(m)
        /\ pc' = [pc EXCEPT ![m] = IF attempt[m] = 0 THEN "ffetch" ELSE "idle"]
        /\ attempt' = [attempt EXCEPT ![m] = 1]
        /\ UNCHANGED <<remote, rver, fetched, fver, base, bver>>
  /\ UNCHANGED <<head, work, pending, clk, started, appended, forgot, added, deletedAt>>

\* Pick the matching runs from every shard after the pull and remove them.
ForgetPick ==
  LET m == ForgetAt
      ids == {r \in Target : \E l \in AllLines(work[m]) : RunOf(l) = r}
  IN
  /\ pc[m] = "fpick"
  /\ IF FIX
       THEN \* Append a rule; remove matching lines from this computer's shard only.
            LET w == [work[m] EXCEPT !.tomb = @ \cup {clk}]
                r == ApplyRules(m, w)
            IN /\ work' = [work EXCEPT ![m] = r]
               /\ head' = [head EXCEPT ![m] = [@ EXCEPT !.sh[m] = r.sh[m], !.tomb = r.tomb]]
               /\ pending' = [pending EXCEPT ![m] = <<ids, clk>>]
               /\ pc' = [pc EXCEPT ![m] = "fpush2"]
               /\ UNCHANGED forgot
       ELSE IF ids = {}
         THEN /\ pc' = [pc EXCEPT ![m] = "idle"]           \* "removed 0 lines"
              /\ forgot' = forgot \cup {<<{}, clk>>}
              /\ UNCHANGED <<work, head, pending>>
         ELSE LET sh2 == [k \in Machines |-> {l \in work[m].sh[k] : RunOf(l) \notin ids}] IN
              /\ work' = [work EXCEPT ![m].sh = sh2]
              /\ head' = [head EXCEPT ![m].sh = sh2]       \* git add -A -- journal; commit
              /\ pending' = [pending EXCEPT ![m] = <<ids, clk>>]
              /\ pc' = [pc EXCEPT ![m] = "fpush2"]
              /\ UNCHANGED forgot
  /\ clk' = clk + 1
  /\ UNCHANGED <<remote, rver, fetched, fver, base, bver, attempt, started,
                 appended, added, deletedAt>>

ForgetPush ==
  LET m == ForgetAt IN
  /\ pc[m] = "fpush2"
  /\ \/ /\ PushOK(m)
        /\ forgot' = forgot \cup {pending[m]}
        /\ pc' = [pc EXCEPT ![m] = "idle"]
        /\ UNCHANGED <<head, work, attempt>>
     \/ /\ Rejected(m) /\ ~FIX
        \* fetch, then git reset --hard origin/main
        /\ fetched' = [fetched EXCEPT ![m] = remote] /\ fver' = [fver EXCEPT ![m] = rver]
        /\ head' = [head EXCEPT ![m] = remote] /\ work' = [work EXCEPT ![m] = remote]
        /\ base' = [base EXCEPT ![m] = remote] /\ bver' = [bver EXCEPT ![m] = rver]
        /\ pc' = [pc EXCEPT ![m] = IF attempt[m] = 0 THEN "fpick" ELSE "idle"]
        /\ attempt' = [attempt EXCEPT ![m] = 1]
        /\ UNCHANGED <<remote, rver, forgot>>
     \/ /\ Rejected(m) /\ FIX
        \* a normal round: the rule file merges by union, nothing is reset
        /\ pc' = [pc EXCEPT ![m] = IF attempt[m] = 0 THEN "ffetch2" ELSE "idle"]
        /\ attempt' = [attempt EXCEPT ![m] = 1]
        /\ UNCHANGED <<remote, rver, fetched, fver, base, bver, head, work, forgot>>
  /\ UNCHANGED <<pending, clk, started, appended, added, deletedAt>>

Next ==
  \/ \E r \in Runs : StartRun(r) \/ ContinueRun(r)
  \/ \E n \in Notes : NoteAdd(n)
  \/ \E m \in Machines, n \in Notes : NoteDelete(m, n)
  \/ \E m \in Machines : BeginSync(m) \/ Fetch(m) \/ SyncPush(m)
  \/ \E m \in Machines : Rebase(m, "rebase", "push")
  \/ BeginForget \/ ForgetRoundPush \/ ForgetPick \/ ForgetPush
  \/ Rebase(ForgetAt, "frebase", "fpush")
  \/ Rebase(ForgetAt, "frebase2", "fpush2")

Spec == Init /\ [][Next]_vars

StateBound == rver <= MaxVer

(***************************************************************************)
(* Invariants: each names the bad state it rules out.                     *)
(***************************************************************************)

TypeOK ==
  /\ \A m \in Machines : work[m].sh[m] \subseteq Lines
  /\ pc \in [Machines -> {"idle", "fetch", "rebase", "push", "ffetch", "frebase",
                          "fpush", "fpick", "fpush2", "ffetch2", "frebase2"}]

\* Bad: a run that `roj forget` removed shows up again in the repository.
ForgottenRunStaysGone ==
  \A f \in forgot : \A l \in Visible(remote) : RunOf(l) \notin f[1]

\* Bad: after `roj forget --project P` finished, a line of a run of P that had
\* already started somewhere (even if not yet pushed) shows in the repository.
ForgetCoversEveryStartedRun ==
  \A f \in forgot : \A l \in Visible(remote) :
     ~(RunOf(l) \in Target /\ started[RunOf(l)] < f[2])

\* Bad: a journal line disappears from the computer that wrote it without a
\* forget having removed it.
NoLostJournalLine ==
  \A l \in appended :
     LET m == Owner[RunOf(l)] IN
     (l \notin work[m].sh[m]) =>
        \/ \E f \in forgot :
              RunOf(l) \in f[1] \/ (RunOf(l) \in Target /\ started[RunOf(l)] < f[2])
        \/ Covered(l, work[m].tomb)   \* FIX: a forget rule this computer received

\* Bad: a note line the person kept is gone from the computer that wrote it.
NoLostNote ==
  \A n \in added :
     (\A m \in Machines : n \notin deletedAt[m]) => n \in work[NoteHome[n]].notes

\* Bad: a note line the person deleted on a computer comes back there.
DeletedNoteStaysDeleted ==
  \A m \in Machines : \A n \in deletedAt[m] : n \notin work[m].notes

(* Vacuity probes: each must be VIOLATED in the fixed model, which shows the  *)
(* checked runs reach the orders that broke the code as written.             *)
ProbeForgetMetLateLine == ~(<<"X", 2>> \in appended /\ (\E f \in forgot : "X" \in f[1])
                             /\ work["B"].tomb # {} /\ pc["B"] = "idle")
ProbeDeletionMetNewNote == ~(deletedAt["A"] = {"N1"} /\ remote.notes = {"N2"} /\ "N2" \in work["A"].notes)

=============================================================================
