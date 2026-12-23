----------------------------- MODULE RojVoice ------------------------------
(***************************************************************************)
(* The voice listener, now built as roj-voice (docs/voice.md); this model   *)
(* is of its design (docs/adr/0020, docs/                                  *)
(* architecture.md section 12, docs/diagrams/voice-parts.mmd and           *)
(* spoken-request.mmd, docs/flows.md section 14):                          *)
(*   wake word -> speech to text -> the listener starts the user's own     *)
(*   agent with the words -> the agent runs /roj as in flow 1 (route, plan, *)
(*   the yes, run) -> a short spoken summary.                              *)
(* Joined with what is built: a ledger's yes is recorded by roj ledger     *)
(* approve <id> with no revision and no session (commands/ledger.rs:508),  *)
(* and a chat that lost its run resumes from the ledger (docs/flows.md     *)
(* section 2: roj ledger show, continue at the first step not done).       *)
(*                                                                         *)
(* The wake word is an everyday word ("Captain" is one of the candidates), *)
(* so another voice in the room can wake the listener.                     *)
(*                                                                         *)
(* LEVEL 0: as designed. LEVEL 1: a yes is bound to the session that read  *)
(* the plan aloud and to that revision (approve --rev N --session S), and  *)
(* the listener sends speech to the session waiting for a yes instead of   *)
(* starting a new agent. LEVEL 2: also, the yes of a step that acts        *)
(* outside the machine is never taken from speech: it needs a typed or     *)
(* terminal yes ([safety] approve = "tty" for voice runs).                 *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS LEVEL

Sessions == {"s1", "s2"}
Speakers == {"person", "other"}
Off == <<"-", "-">>     \* a session not started

VARIABLES
  words,      \* each session's opening words, or Off while not started
  planRev,    \* the open ledger's revision (0 = no plan yet)
  owner,      \* the session that wrote the plan
  heard,      \* <<session, rev>>: the plan read aloud in that session
  yesIn,      \* <<session, speaker, via>>: a yes that reached a session
  approvals,  \* [s, rev, speaker, via] recorded by roj ledger approve
  ran         \* the outside step ran, with the approval it ran on

vars == <<words, planRev, owner, heard, yesIn, approvals, ran>>

Init == /\ words = [s \in Sessions |-> Off] /\ planRev = 0 /\ owner = "-"
        /\ heard = {} /\ yesIn = {} /\ approvals = {} /\ ran = {}

\* The listener hears the wake word and starts a new agent with the words.
\* At level 1+ speech goes to a session already waiting for a yes.
Wake(s, sp, w) ==
  /\ words[s] = Off
  /\ LEVEL >= 1 => ~(\E t \in Sessions : words[t] # Off /\ <<t, planRev>> \in heard)
  /\ words' = [words EXCEPT ![s] = <<w, sp>>]
  /\ UNCHANGED <<planRev, owner, heard, yesIn, approvals, ran>>

\* A session started with a request plans and reads the plan aloud.
PlanAndRead(s) ==
  /\ words[s] # Off /\ words[s][1] = "plan this" /\ planRev = 0
  /\ planRev' = 1 /\ owner' = s
  /\ heard' = heard \cup {<<s, 1>>}
  /\ UNCHANGED <<words, yesIn, approvals, ran>>

\* The person asks for a change; the plan is revised and read aloud again.
ReviseAndRead(s) ==
  /\ owner = s /\ planRev = 1
  /\ planRev' = 2 /\ heard' = heard \cup {<<s, 2>>}
  /\ UNCHANGED <<words, owner, yesIn, approvals, ran>>

\* Someone says "go" while a session listens (dictation types it in).
SpeakYes(s, sp) ==
  /\ words[s] # Off /\ planRev > 0
  /\ yesIn' = yesIn \cup {<<s, sp, "voice">>}
  /\ UNCHANGED <<words, planRev, owner, heard, approvals, ran>>

\* The person types yes at the keyboard of the session's host.
TypeYes(s) ==
  /\ words[s] # Off /\ planRev > 0
  /\ yesIn' = yesIn \cup {<<s, "person", "typed">>}
  /\ UNCHANGED <<words, planRev, owner, heard, approvals, ran>>

\* A session started with "go" finds the open ledger and resumes it: its
\* opening words are its yes (flows section 2: resume from the ledger).
Resume(s) ==
  /\ words[s] # Off /\ words[s][1] = "go" /\ planRev > 0 /\ owner # s
  /\ yesIn' = yesIn \cup {<<s, words[s][2], "voice">>}
  /\ UNCHANGED <<words, planRev, owner, heard, approvals, ran>>

\* roj ledger approve: as built it binds the yes to the current revision.
Approve(s, sp, via) ==
  /\ <<s, sp, via>> \in yesIn
  /\ LEVEL >= 1 => <<s, planRev>> \in heard
  /\ approvals' = approvals \cup {[s |-> s, rev |-> planRev, speaker |-> sp, via |-> via]}
  /\ UNCHANGED <<words, planRev, owner, heard, yesIn, ran>>

\* The outside step runs on a yes for the current revision.
RunOutside ==
  /\ \E a \in approvals :
       /\ a.rev = planRev
       /\ LEVEL >= 2 => a.via = "typed"
       /\ ran' = ran \cup {a}
  /\ UNCHANGED <<words, planRev, owner, heard, yesIn, approvals>>

Next == \/ \E s \in Sessions, sp \in Speakers, w \in {"plan this", "go"} : Wake(s, sp, w)
        \/ \E s \in Sessions : PlanAndRead(s) \/ ReviseAndRead(s) \/ Resume(s) \/ TypeYes(s)
        \/ \E s \in Sessions, sp \in Speakers : SpeakYes(s, sp)
        \/ \E s \in Sessions, sp \in Speakers, via \in {"voice", "typed"} : Approve(s, sp, via)
        \/ RunOutside

Spec == Init /\ [][Next]_vars

\* Bad state: a yes is recorded in a session that never read that plan revision aloud.
YesFromSessionThatReadIt == \A a \in approvals : <<a.s, a.rev>> \in heard

\* Bad state: the outside step ran on a yes that was not the person's own,
\* given for the plan they heard.
OutsideRanOnPersonsYes ==
  \A a \in ran : a.speaker = "person" /\ <<a.s, a.rev>> \in heard
=============================================================================
