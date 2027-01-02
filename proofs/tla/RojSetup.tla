----------------------------- MODULE RojSetup ------------------------------
(***************************************************************************)
(* roj setup, as built (crates/roj-core/src/commands/setup.rs):            *)
(*   plan   - read every target first: Roj's own files (the skill and the  *)
(*            files that go with it), the MCP config of an MCP host        *)
(*            (mcp_config.rs), the list of files in OpenCode's config      *)
(*            (opencode.rs), the instruction file the start line goes      *)
(*            in. A file at one of Roj's places that Roj did not write     *)
(*            stops the run with nothing written (host.rs, plan_write);    *)
(*   apply  - save roj.toml, write Roj's own files (write_own), write the  *)
(*            MCP config (write_person_file), OpenCode's list the same     *)
(*            way, then the start line (setup/start_line.rs). Where        *)
(*            OpenCode reads the line in Claude's file already, Roj's file *)
(*            comes out of the list and does not go in.                    *)
(* Two setup runs may overlap (two shells); each run may stop part-way     *)
(* (crash) and be run again. The person, their editor or another program   *)
(* may edit the instruction file, the MCP config or OpenCode's config at   *)
(* any time. The instruction file may be a link into the person's dotfiles.*)
(* An app whose folder a variable moved has one more such file or config   *)
(* (ADR-0061, ADR-0062), edited the same way; the spec keeps to one of     *)
(* each.                                                                   *)
(*                                                                         *)
(* FIX = TRUE: the start line goes through write_person_file (a link is    *)
(* written through), and each person-owned file is read again and the edit *)
(* recomputed at the moment of writing.                                    *)
(*                                                                         *)
(* R8: Roj overwrites no file it did not write, and setting up loses       *)
(* nothing the person wrote in their own files.                            *)
(* LOOK_AGAIN = TRUE: each of Roj's own files is looked at again right     *)
(* before it is written (setup.rs, write_own). Before that fix a file the  *)
(* person made there after the plan was replaced. The look and the write   *)
(* are one step here; in the program a moment is left between them.        *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS FIX, LOOK_AGAIN, Runs

VARIABLES
  instr,     \* the instruction file: [lines : SUBSET Lines, starts : 0..2, link : BOOLEAN]
  mcp,       \* the MCP config's server entries
  list,      \* the entries of the list in OpenCode's config
  elsewhere, \* OpenCode reads the line in Claude's file, where an earlier Roj wrote it
  own,       \* Roj's own files, each "none", "roj" (Roj wrote it) or "person"
  manifest,
  pc,        \* each run's place
  seenInstr, \* each run's plan-time copy of the instruction file's lines
  seenMcp,   \* each run's plan-time copy of the MCP entries
  seenList,  \* each run's plan-time copy of OpenCode's list
  edited,    \* ghost: lines and entries the person added
  doneOnce   \* ghost: some run finished

vars == <<instr, mcp, list, elsewhere, own, manifest, pc, seenInstr, seenMcp, seenList, edited, doneOnce>>

Files == {"skill", "helper"}
Lines == {"mine1", "mine2"}
Entries == {"other1", "other2", "roj"}
Listed == {"rules1", "rules2", "roj"}

Init ==
  /\ instr = [lines |-> {"mine1"}, starts |-> 0, link |-> TRUE]
  /\ mcp = {"other1"}
  /\ list \in {{"rules1"}, {"rules1", "roj"}}
  /\ elsewhere \in BOOLEAN
  /\ own \in [Files -> {"none", "person"}] /\ manifest = FALSE
  /\ pc = [r \in Runs |-> "idle"]
  /\ seenInstr = [r \in Runs |-> {}]
  /\ seenMcp = [r \in Runs |-> {}]
  /\ seenList = [r \in Runs |-> {}]
  /\ edited = {f \in Files : own[f] = "person"}
  /\ doneOnce = FALSE

Plan(r) ==
  /\ pc[r] = "idle"
  /\ \A f \in Files : own[f] # "person"
  /\ seenInstr' = [seenInstr EXCEPT ![r] = instr.lines]
  /\ seenMcp' = [seenMcp EXCEPT ![r] = mcp]
  /\ seenList' = [seenList EXCEPT ![r] = list]
  /\ pc' = [pc EXCEPT ![r] = "manifest"]
  /\ UNCHANGED <<instr, mcp, list, own, manifest, edited, doneOnce>>

WriteManifest(r) == /\ pc[r] = "manifest" /\ manifest' = TRUE
                    /\ pc' = [pc EXCEPT ![r] = "skill"]
                    /\ UNCHANGED <<instr, mcp, list, own, seenInstr, seenMcp, seenList, edited, doneOnce>>

After == [skill |-> "helper", helper |-> "mcp"]

\* A file that is the person's by now stops the run; it can be run again.
WriteOwn(r, f) ==
  /\ pc[r] = f
  /\ IF LOOK_AGAIN /\ own[f] = "person"
     THEN pc' = [pc EXCEPT ![r] = "idle"] /\ UNCHANGED own
     ELSE pc' = [pc EXCEPT ![r] = After[f]] /\ own' = [own EXCEPT ![f] = "roj"]
  /\ UNCHANGED <<instr, mcp, list, manifest, seenInstr, seenMcp, seenList, edited, doneOnce>>

\* mcp_config::with_entry on the text read at plan time, then write_person_file.
WriteMcp(r) == /\ pc[r] = "mcp"
               /\ mcp' = (IF FIX THEN mcp ELSE seenMcp[r]) \cup {"roj"}
               /\ pc' = [pc EXCEPT ![r] = "list"]
               /\ UNCHANGED <<instr, list, own, manifest, seenInstr, seenMcp, seenList, edited, doneOnce>>

\* opencode::listed or unlisted on the configs as they are, then write_person_file.
WriteList(r) == /\ pc[r] = "list"
                /\ LET now == IF FIX THEN list ELSE seenList[r]
                   IN list' = IF elsewhere THEN now \ {"roj"} ELSE now \cup {"roj"}
                /\ pc' = [pc EXCEPT ![r] = "start"]
                /\ UNCHANGED <<instr, mcp, own, manifest, seenInstr, seenMcp, seenList, edited, doneOnce>>

\* host::with_start_line on the text read at plan time, then write_atomic,
\* which renames a new file over the path: a link becomes a plain file.
WriteStart(r) ==
  /\ pc[r] = "start"
  /\ instr' = [lines |-> IF FIX THEN instr.lines ELSE seenInstr[r],
               starts |-> IF instr.starts > 0 THEN instr.starts ELSE 1,
               link |-> IF FIX THEN instr.link ELSE FALSE]
  /\ pc' = [pc EXCEPT ![r] = "done"]
  /\ doneOnce' = TRUE
  /\ UNCHANGED <<mcp, list, own, manifest, seenInstr, seenMcp, seenList, edited>>

\* A run stops part-way; it can be run again from the start.
Crash(r) == /\ pc[r] \notin {"idle", "done"}
            /\ pc' = [pc EXCEPT ![r] = "idle"]
            /\ UNCHANGED <<instr, mcp, list, own, manifest, seenInstr, seenMcp, seenList, edited, doneOnce>>

PersonEditsInstr == /\ "mine2" \notin instr.lines
                    /\ instr' = [instr EXCEPT !.lines = @ \cup {"mine2"}]
                    /\ edited' = edited \cup {"mine2"}
                    /\ UNCHANGED <<mcp, list, own, manifest, pc, seenInstr, seenMcp, seenList, doneOnce>>

OtherProgramEditsMcp == /\ "other2" \notin mcp
                        /\ mcp' = mcp \cup {"other2"}
                        /\ edited' = edited \cup {"other2"}
                        /\ UNCHANGED <<instr, list, own, manifest, pc, seenInstr, seenMcp, seenList, doneOnce>>

PersonEditsList == /\ "rules2" \notin list
                   /\ list' = list \cup {"rules2"}
                   /\ edited' = edited \cup {"rules2"}
                   /\ UNCHANGED <<instr, mcp, own, manifest, pc, seenInstr, seenMcp, seenList, doneOnce>>

\* The person puts a file of their own at one of Roj's places, or takes it away again.
PersonOwnFile(f) ==
  /\ \/ own[f] # "person" /\ own' = [own EXCEPT ![f] = "person"] /\ edited' = edited \cup {f}
     \/ own[f] = "person" /\ own' = [own EXCEPT ![f] = "none"] /\ edited' = edited \ {f}
  /\ UNCHANGED <<instr, mcp, list, manifest, pc, seenInstr, seenMcp, seenList, doneOnce>>

Next ==
  /\ UNCHANGED elsewhere
  /\ \/ PersonEditsInstr \/ OtherProgramEditsMcp \/ PersonEditsList
     \/ \E f \in Files : PersonOwnFile(f)
     \/ \E r \in Runs : Plan(r) \/ WriteManifest(r) \/ (\E f \in Files : WriteOwn(r, f))
                        \/ WriteMcp(r) \/ WriteList(r) \/ WriteStart(r) \/ Crash(r)

Spec == Init /\ [][Next]_vars

\* Bad state: the start line is in the file twice.
StartLineOnce == instr.starts <= 1

\* Bad state: a line the person wrote in their instruction file is gone.
PersonLinesKept == \A l \in edited \cap Lines : l \in instr.lines

\* Bad state: another program's MCP server entry is gone.
OtherEntriesKept == \A e \in edited \cap Entries : e \in mcp

\* Bad state: a file the person named in OpenCode's list is gone from it.
ListedFilesKept == \A e \in edited \cap Listed : e \in list

\* Bad state: the person's linked instruction file is now a separate copy, so
\* their dotfiles no longer feed it.
LinkKept == instr.link

\* Bad state: a file the person made at one of Roj's places is no longer theirs.
PersonFilesKept == \A f \in edited \cap Files : own[f] = "person"

\* Bad state: a setup run finished and a shared file lacks what it writes there, or OpenCode
\* reads the line twice or not at all.
Converged == doneOnce => /\ manifest /\ "roj" \in mcp /\ instr.starts = 1
                         /\ ("roj" \in list) = ~elsewhere

R8 == PersonFilesKept /\ PersonLinesKept /\ OtherEntriesKept /\ ListedFilesKept /\ LinkKept
=============================================================================
