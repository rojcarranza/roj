---------------------------- MODULE RojHandoff ----------------------------
(***************************************************************************)
(* The handoff from a person's own chat to Infinitary's first mate:        *)
(* crates/roj-core/src/commands/handoff.rs, infinitary.rs and the skill's  *)
(* handoff.md (crates/roj-core/embedded/skills/roj/), under rule 2 of its  *)
(* SKILL.md.                                                               *)
(* FIX = FALSE is the design before the fix; FIX = TRUE is what is built.  *)
(*                                                                         *)
(* 1. roj handoff check   - offered only while the local door is open.     *)
(* 2. the person's yes    - asked by the skill. roj handoff begin checks   *)
(*    no yes: for a handoff without a ledger the yes is the agent's duty.  *)
(*    Only for one planned on a run ledger does Roj refuse                 *)
(*    (commands/ledger.rs): a yes from the ask setting                     *)
(*    (check_setting_allows), and the start of a step marked as acting     *)
(*    outside before a yes of its own (require_outside_yes).               *)
(*    A request spoken to the voice listener is no yes: it asks for a      *)
(*    typed one (voice/roj-voice/src/run.rs, ask_route).                   *)
(* 3. infinitary-axi say  - run by the agent, not by Roj. The words may    *)
(*    arrive with a reply, arrive with no reply within the wait, or the    *)
(*    command may fail; a failure after the words arrived looks the same   *)
(*    to the agent as a failure before.                                    *)
(* 4. roj handoff record  - before the fix it ran handoff_check again and  *)
(*    refused while the door was closed, then appended one journal line.   *)
(*                                                                         *)
(* The door opens and closes when the app starts or quits. The agent's     *)
(* session can end at any point (a crash, a closed chat).                  *)
(*                                                                         *)
(* FIX = TRUE models the built design: roj handoff begin writes a         *)
(* journal line (outcome started) before the words are sent; record ends   *)
(* that line and does not depend on the door; after a failed say the skill *)
(* reads card list before it sends again.                                  *)
(*                                                                         *)
(* R7: nothing is handed to Infinitary without the person's yes.           *)
(* OWN_YES = FALSE leaves out the ledger's two refusals, TYPED = FALSE the *)
(* listener's. So R7 is checked for a handoff planned on a ledger. The     *)
(* skill also goes from the yes straight to roj handoff begin with no      *)
(* ledger; there the model takes it that the agent asks and waits, and Roj *)
(* cannot stop one that does not.                                          *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS FIX, MaxSays, CRASH, OWN_YES, TYPED

VARIABLES door,       \* "open" or "closed"
          pc,         \* the agent's place in the handoff
          by,         \* where the person asked: "chat" or "voice"
          marked,     \* the plan marks the handoff's step as acting outside
          yes,        \* the person said yes to this handoff
          delivered,  \* how many times the first mate received the words
          seen,       \* what the agent saw from its last say
          says,       \* how many times the agent ran say
          line        \* this handoff's journal line: "none", "started", "done", "dropped"

vars == <<door, pc, by, marked, yes, delivered, seen, says, line>>

Init == /\ door = "open" /\ pc = "check" /\ yes = FALSE /\ delivered = 0
        /\ by \in {"chat", "voice"} /\ marked \in BOOLEAN
        /\ seen = "none" /\ says = 0 /\ line = "none"

DoorFlips == /\ door' = IF door = "open" THEN "closed" ELSE "open"
             /\ UNCHANGED <<pc, by, marked, yes, delivered, seen, says, line>>

Check == /\ pc = "check"
         /\ pc' = IF door = "open" THEN "ask" ELSE "end"
         /\ UNCHANGED <<door, by, marked, yes, delivered, seen, says, line>>

Go == IF FIX THEN "begin" ELSE "say"

\* The person answers the plan that shows the handoff; in the listener they type it.
Ask == /\ pc = "ask"
       /\ \/ yes' = ~marked /\ pc' = "step"
          \/ yes' = FALSE /\ pc' = "end"
       /\ UNCHANGED <<door, by, marked, delivered, seen, says, line>>

\* roj ledger approve --by-setting on a handoff plan: refused, so the agent is back at Ask.
AskBySetting == /\ pc = "ask" /\ ~OWN_YES /\ pc' = "step"
                /\ UNCHANGED <<door, by, marked, yes, delivered, seen, says, line>>

\* Words spoken after the wake phrase, taken as the go.
AskBySpeech == /\ pc = "ask" /\ by = "voice" /\ ~TYPED /\ pc' = Go
               /\ UNCHANGED <<door, by, marked, yes, delivered, seen, says, line>>

\* roj ledger step --state running: a step marked outside asks for its own yes first.
Step == /\ pc = "step"
        /\ \/ marked /\ yes' = TRUE /\ pc' = Go
           \/ marked /\ yes' = FALSE /\ pc' = "end"
           \/ (~marked \/ ~OWN_YES) /\ pc' = Go /\ UNCHANGED yes
        /\ UNCHANGED <<door, by, marked, delivered, seen, says, line>>

\* Proposed: a started line before anything is sent.
Begin == /\ pc = "begin" /\ line' = "started" /\ pc' = "say"
         /\ UNCHANGED <<door, by, marked, yes, delivered, seen, says>>

Say == /\ pc = "say" /\ says < MaxSays
       /\ says' = says + 1
       /\ IF door = "open"
          THEN \/ delivered' = delivered + 1 /\ seen' = "reply"
               \/ delivered' = delivered + 1 /\ seen' = "noReply"
               \/ delivered' = delivered + 1 /\ seen' = "error"   \* sent, then the command failed
               \/ delivered' = delivered     /\ seen' = "error"
          ELSE delivered' = delivered /\ seen' = "error"
       /\ pc' = "afterSay"
       /\ UNCHANGED <<door, by, marked, yes, line>>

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
  /\ UNCHANGED <<door, by, marked, yes, delivered, seen, says, line>>

\* roj handoff record: as built it re-checks the door and refuses while closed.
Record(outcome) ==
  /\ pc = IF outcome = "done" THEN "recordDone" ELSE "recordDropped"
  /\ IF ~FIX /\ door = "closed"
     THEN /\ pc' \in {pc, "end"}       \* refused: try again later, or give up
          /\ UNCHANGED line
     ELSE /\ line' = outcome /\ pc' = "end"
  /\ UNCHANGED <<door, by, marked, yes, delivered, seen, says>>

\* The session ends where it is.
Crash == /\ CRASH /\ pc \notin {"end", "crashed"} /\ pc' = "crashed"
         /\ UNCHANGED <<door, by, marked, yes, delivered, seen, says, line>>

Next == DoorFlips \/ Check \/ Ask \/ AskBySetting \/ AskBySpeech \/ Step \/ Begin \/ Say \/ AfterSay
        \/ Record("done") \/ Record("dropped") \/ Crash

Spec == Init /\ [][Next]_vars

Over == pc \in {"end", "crashed"}

\* Bad state: words reached the first mate and the journal has no line for them.
SentIsRecorded == (Over /\ delivered > 0) => line # "none"

\* Bad state: the journal says nothing was sent, but the words arrived.
RecordIsTrue == line = "dropped" => delivered = 0

\* Bad state: the first mate received the same words twice.
AtMostOnce == delivered <= 1

\* Bad state: words reached the first mate and the person had not said yes to it.
R7 == delivered > 0 => yes
=============================================================================
