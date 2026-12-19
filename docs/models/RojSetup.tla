----------------------------- MODULE RojSetup ------------------------------
(***************************************************************************)
(* roj setup, as built (crates/roj-core/src/commands/setup.rs:73-139):     *)
(*   plan   - read every target first: the host's skill and crew files,    *)
(*            the MCP config of an MCP host (mcp_config.rs), the           *)
(*            instruction file the start line goes in (setup.rs:308-356);  *)
(*   apply  - save roj.toml, write the skill and crew files (write_atomic), *)
(*            write the MCP config (write_person_file, from the text read  *)
(*            at plan time), then the start line (write_atomic of the text *)
(*            read at plan time plus the line, setup.rs:358-372).          *)
(* Two setup runs may overlap (two shells); each run may stop part-way     *)
(* (crash) and be run again. The person, their editor or another program   *)
(* may edit the instruction file or the MCP config at any time. The        *)
(* instruction file may be a link into the person's dotfiles.              *)
(*                                                                         *)
(* FIX = TRUE: the start line goes through write_person_file (a link is    *)
(* written through), and each person-owned file is read again and the edit *)
(* recomputed at the moment of writing.                                    *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS FIX, Runs

VARIABLES
  instr,     \* the instruction file: [lines : SUBSET Lines, starts : 0..2, link : BOOLEAN]
  mcp,       \* the MCP config's server entries
  skill, crew, manifest,
  pc,        \* each run's place
  seenInstr, \* each run's plan-time copy of the instruction file's lines
  seenMcp,   \* each run's plan-time copy of the MCP entries
  edited,    \* ghost: lines and entries the person added
  doneOnce   \* ghost: some run finished

vars == <<instr, mcp, skill, crew, manifest, pc, seenInstr, seenMcp, edited, doneOnce>>

Lines == {"mine1", "mine2"}
Entries == {"other1", "other2", "roj"}

Init ==
  /\ instr = [lines |-> {"mine1"}, starts |-> 0, link |-> TRUE]
  /\ mcp = {"other1"}
  /\ skill = FALSE /\ crew = FALSE /\ manifest = FALSE
  /\ pc = [r \in Runs |-> "idle"]
  /\ seenInstr = [r \in Runs |-> {}]
  /\ seenMcp = [r \in Runs |-> {}]
  /\ edited = {}
  /\ doneOnce = FALSE

Plan(r) ==
  /\ pc[r] = "idle"
  /\ seenInstr' = [seenInstr EXCEPT ![r] = instr.lines]
  /\ seenMcp' = [seenMcp EXCEPT ![r] = mcp]
  /\ pc' = [pc EXCEPT ![r] = "manifest"]
  /\ UNCHANGED <<instr, mcp, skill, crew, manifest, edited, doneOnce>>

WriteManifest(r) == /\ pc[r] = "manifest" /\ manifest' = TRUE
                    /\ pc' = [pc EXCEPT ![r] = "hosts"]
                    /\ UNCHANGED <<instr, mcp, skill, crew, seenInstr, seenMcp, edited, doneOnce>>

WriteSkill(r) == /\ pc[r] = "hosts" /\ skill' = TRUE
                 /\ pc' = [pc EXCEPT ![r] = "crew"]
                 /\ UNCHANGED <<instr, mcp, crew, manifest, seenInstr, seenMcp, edited, doneOnce>>

WriteCrew(r) == /\ pc[r] = "crew" /\ crew' = TRUE
                /\ pc' = [pc EXCEPT ![r] = "mcp"]
                /\ UNCHANGED <<instr, mcp, skill, manifest, seenInstr, seenMcp, edited, doneOnce>>

\* mcp_config::with_entry on the text read at plan time, then write_person_file.
WriteMcp(r) == /\ pc[r] = "mcp"
               /\ mcp' = (IF FIX THEN mcp ELSE seenMcp[r]) \cup {"roj"}
               /\ pc' = [pc EXCEPT ![r] = "start"]
               /\ UNCHANGED <<instr, skill, crew, manifest, seenInstr, seenMcp, edited, doneOnce>>

\* host::with_start_line on the text read at plan time, then write_atomic,
\* which renames a new file over the path: a link becomes a plain file.
WriteStart(r) ==
  /\ pc[r] = "start"
  /\ instr' = [lines |-> IF FIX THEN instr.lines ELSE seenInstr[r],
               starts |-> IF instr.starts > 0 THEN instr.starts ELSE 1,
               link |-> IF FIX THEN instr.link ELSE FALSE]
  /\ pc' = [pc EXCEPT ![r] = "done"]
  /\ doneOnce' = TRUE
  /\ UNCHANGED <<mcp, skill, crew, manifest, seenInstr, seenMcp, edited>>

\* A run stops part-way; it can be run again from the start.
Crash(r) == /\ pc[r] \notin {"idle", "done"}
            /\ pc' = [pc EXCEPT ![r] = "idle"]
            /\ UNCHANGED <<instr, mcp, skill, crew, manifest, seenInstr, seenMcp, edited, doneOnce>>

PersonEditsInstr == /\ "mine2" \notin instr.lines
                    /\ instr' = [instr EXCEPT !.lines = @ \cup {"mine2"}]
                    /\ edited' = edited \cup {"mine2"}
                    /\ UNCHANGED <<mcp, skill, crew, manifest, pc, seenInstr, seenMcp, doneOnce>>

OtherProgramEditsMcp == /\ "other2" \notin mcp
                        /\ mcp' = mcp \cup {"other2"}
                        /\ edited' = edited \cup {"other2"}
                        /\ UNCHANGED <<instr, skill, crew, manifest, pc, seenInstr, seenMcp, doneOnce>>

Next == \/ PersonEditsInstr \/ OtherProgramEditsMcp
        \/ \E r \in Runs : Plan(r) \/ WriteManifest(r) \/ WriteSkill(r) \/ WriteCrew(r)
                           \/ WriteMcp(r) \/ WriteStart(r) \/ Crash(r)

Spec == Init /\ [][Next]_vars

\* Bad state: the start line is in the file twice.
StartLineOnce == instr.starts <= 1

\* Bad state: a line the person wrote in their instruction file is gone.
PersonLinesKept == \A l \in edited \cap Lines : l \in instr.lines

\* Bad state: another program's MCP server entry is gone.
OtherEntriesKept == \A e \in edited \cap Entries : e \in mcp

\* Bad state: the person's linked instruction file is now a separate copy, so
\* their dotfiles no longer feed it.
LinkKept == instr.link

\* Bad state: a setup run finished and something it writes is missing.
Converged == doneOnce => skill /\ crew /\ manifest /\ "roj" \in mcp /\ instr.starts = 1
=============================================================================
