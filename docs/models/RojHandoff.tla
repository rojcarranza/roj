---------------------------- MODULE RojHandoff ----------------------------
(***************************************************************************)
(* The handoff from a person's own chat to Infinitary's first mate, as     *)
(* built: crates/roj-core/src/commands/handoff.rs, infinitary.rs and the   *)
(* skill's "Handoff" section (skills/roj/SKILL.md:132-139).                *)
(*                                                                         *)
(* 1. roj handoff check   - offered only while the local door is open.     *)
(* 2. the person's yes    - asked by the skill; Roj records no yes.        *)
(* 3. infinitary-axi say  - run by the agent, not by Roj. The words may    *)
(*    arrive with a reply, arrive with no reply within the wait, or the    *)
(*    command may fail; a failure after the words arrived looks the same   *)
(*    to the agent as a failure before.                                    *)
(* 4. roj handoff record  - runs handoff_check again and refuses while     *)
(*    the door is closed (handoff.rs:106-112), then appends one journal    *)
(*    line with a new id (handoff.rs:124-141).                             *)
(*                                                                         *)
(* The door opens and closes when the app starts or quits. The agent's     *)
(* session can end at any point (a crash, a closed chat).                  *)
(*                                                                         *)
(* FIX = TRUE models the proposed design: roj handoff begin writes a       *)
(* journal line (outcome started) before the words are sent; record ends   *)
(* that line and does not depend on the door; after a failed say the skill *)
(* reads card list before it sends again.                                  *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS FIX, MaxSays, CRASH

VARIABLES door,       \* "open" or "closed"
          pc,         \* the agent's place in the handoff
          yes,        \* the person said yes
          delivered,  \* how many times the first mate received the words
          seen,       \* what the agent saw from its last say
          says,       \* how many times the agent ran say
          line        \* this handoff's journal line: "none", "started", "done", "dropped"

vars == <<door, pc, yes, delivered, seen, says, line>>

Init == /\ door = "open" /\ pc = "check" /\ yes = FALSE /\ delivered = 0
        /\ seen = "none" /\ says = 0 /\ line = "none"

DoorFlips == /\ door' = IF door = "open" THEN "closed" ELSE "open"
             /\ UNCHANGED <<pc, yes, delivered, seen, says, line>>

Check == /\ pc = "check"
         /\ pc' = IF door = "open" THEN "ask" ELSE "end"
         /\ UNCHANGED <<door, yes, delivered, seen, says, line>>

Ask == /\ pc = "ask"
       /\ \/ yes' = TRUE /\ pc' = IF FIX THEN "begin" ELSE "say"
          \/ yes' = FALSE /\ pc' = "end"
       /\ UNCHANGED <<door, delivered, seen, says, line>>

\* Proposed: a started line before anything is sent.
Begin == /\ pc = "begin" /\ line' = "started" /\ pc' = "say"
         /\ UNCHANGED <<door, yes, delivered, seen, says>>

Say == /\ pc = "say" /\ says < MaxSays
       /\ says' = says + 1
       /\ IF door = "open"
          THEN \/ delivered' = delivered + 1 /\ seen' = "reply"
               \/ delivered' = delivered + 1 /\ seen' = "noReply"
               \/ delivered' = delivered + 1 /\ seen' = "error"   \* sent, then the command failed
               \/ delivered' = delivered     /\ seen' = "error"
          ELSE delivered' = delivered /\ seen' = "error"
       /\ pc' = "afterSay"
       /\ UNCHANGED <<door, yes, line>>

\* After say: the skill records; after an error it may send again.
AfterSay ==
  /\ pc = "afterSay"
  /\ IF seen = "error"
     THEN IF FIX
          \* Proposed: read card list (only while the door is open) before sending again.
          THEN /\ door = "open"
               /\ pc' = IF delivered > 0 THEN "recordDone" ELSE "say"
          ELSE pc' \in {"say", "recordDropped"}
     ELSE pc' = "recordDone"
  /\ UNCHANGED <<door, yes, delivered, seen, says, line>>

\* roj handoff record: as built it re-checks the door and refuses while closed.
Record(outcome) ==
  /\ pc = IF outcome = "done" THEN "recordDone" ELSE "recordDropped"
  /\ IF ~FIX /\ door = "closed"
     THEN /\ pc' \in {pc, "end"}       \* refused: try again later, or give up
          /\ UNCHANGED line
     ELSE /\ line' = outcome /\ pc' = "end"
  /\ UNCHANGED <<door, yes, delivered, seen, says>>

\* The session ends where it is.
Crash == /\ CRASH /\ pc \notin {"end", "crashed"} /\ pc' = "crashed"
         /\ UNCHANGED <<door, yes, delivered, seen, says, line>>

Next == DoorFlips \/ Check \/ Ask \/ Begin \/ Say \/ AfterSay
        \/ Record("done") \/ Record("dropped") \/ Crash

Spec == Init /\ [][Next]_vars

Over == pc \in {"end", "crashed"}

\* Bad state: words reached the first mate and the journal has no line for them.
SentIsRecorded == (Over /\ delivered > 0) => line # "none"

\* Bad state: the journal says nothing was sent, but the words arrived.
RecordIsTrue == line = "dropped" => delivered = 0

\* Bad state: the first mate received the same words twice.
AtMostOnce == delivered <= 1

\* Bad state: words sent with no yes (the agent's duty; Roj cannot see it).
NoSendWithoutYes == delivered > 0 => yes
=============================================================================
