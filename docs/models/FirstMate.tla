----------------------------- MODULE FirstMate -----------------------------
(***************************************************************************)
(* Who reacts to a typed or spoken "first mate" on one computer.           *)
(*   roj  crates/roj-core: embedded/skills/roj/handoff.md,                 *)
(*        src/commands/handoff.rs                                          *)
(*   roj  voice/roj-voice: run.rs (ask_route), claude.rs                   *)
(*   rojcarranza/skills  commands/firstmate.md  (/firstmate)               *)
(* Builds on RojHandoff.tla (one handoff on its own) and RojVoice.tla (the *)
(* yes by voice).                                                          *)
(*                                                                         *)
(* Rules, in plain words                                                   *)
(*  Once       One request reaches the first mate at most once.            *)
(*  AskOrYes   Nothing is sent unless the person asked for the first mate  *)
(*             or said yes to that send.                                   *)
(*  RojYes     roj's own rule for every send: a yes comes first.           *)
(*  VoiceTyped Nothing the listener heard is sent without a typed yes, so  *)
(*             the wake phrase alone sends nothing.                        *)
(*  RojLine    A send by roj always has a journal line.                    *)
(*                                                                         *)
(* Which skill Claude Code starts is a model's choice, so it is free here: *)
(* none, either, or (PICKS = 2) both for one request. Once a skill is      *)
(* started, Claude is taken to follow its text.                            *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS
  Reqs,      \* the person's requests
  FM,        \* /firstmate here: "none", "typedOnly", "phrase", "askFirst"
  ROJ,       \* roj's skill is installed
  VOICE,     \* the listener: "none", "login" (nobody can type), "terminal"
  DOOR,      \* "shut": the commands find no open door; "flips": it opens and shuts
  CHATASKS,  \* Claude Code asks before it starts a command (FALSE = auto mode)
  PICKS,     \* how many skills Claude may start for one request in one session
  GATE,      \* roj-voice takes only a typed yes for a shell, a skill, a send
  ROJASKS,   \* roj waits for the yes before a handoff
  TWICE      \* who steps aside once the other skill sent the words in that chat:
             \* "none", "fm" (/firstmate only) or "both"

Sessions == {"chat", "voice"}
Tools == {"fm", "roj"}
Routes == Sessions \X Tools
Off == [how |-> "-", what |-> "-"]
MaxSays == 2

VARIABLES
  door,   \* the door the commands look for is open
  req,    \* how each request was made and what it was
  heard,  \* the sessions whose Claude received its words
  st,     \* each route's place
  yes,    \* the person's yes for that route's send
  sent,   \* how many times each route's words reached the first mate
  says,   \* how many times each route ran say
  line    \* roj's journal line for that session's handoff

vars == <<door, req, heard, st, yes, sent, says, line>>

Init ==
  /\ door \in (IF DOOR = "shut" THEN {FALSE} ELSE BOOLEAN)
  /\ req = [r \in Reqs |-> Off]
  /\ heard = [r \in Reqs |-> {}]
  /\ st = [r \in Reqs |-> [x \in Routes |-> "idle"]]
  /\ yes = [r \in Reqs |-> [x \in Routes |-> FALSE]]
  /\ sent = [r \in Reqs |-> [x \in Routes |-> 0]]
  /\ says = [r \in Reqs |-> [x \in Routes |-> 0]]
  /\ line = [r \in Reqs |-> [s \in Sessions |-> "none"]]

Got(r) == sent[r][<<"chat","fm">>] + sent[r][<<"chat","roj">>]
        + sent[r][<<"voice","fm">>] + sent[r][<<"voice","roj">>]
Set(r, x, v) == st' = [st EXCEPT ![r][x] = v]
Started(r, s) == Cardinality({t \in Tools : st[r][<<s, t>>] # "idle"})

DoorFlips == /\ DOOR = "flips" /\ door' = ~door
             /\ UNCHANGED <<req, heard, st, yes, sent, says, line>>

\* slash: types /firstmate. typed: types words with the phrase in the chat.
\* spoken: says them to the room. dictated: dictates into the chat, aloud.
\* asks: asks for the first mate. mentions: has the phrase, meant for Claude.
\* wakeOnly: the wake phrase and nothing else.
Request(r, how, what) ==
  /\ req[r] = Off
  /\ how = "slash" => FM # "none" /\ what = "asks"
  /\ how = "spoken" => VOICE # "none"
  /\ what = "wakeOnly" => how = "spoken"
  /\ req' = [req EXCEPT ![r] = [how |-> how, what |-> what]]
  /\ heard' = [heard EXCEPT ![r] = IF how = "spoken" THEN {} ELSE {"chat"}]
  /\ IF how = "slash"   \* the typed command starts at once, and is the yes
     THEN Set(r, <<"chat","fm">>, "ready") /\ yes' = [yes EXCEPT ![r][<<"chat","fm">>] = TRUE]
     ELSE UNCHANGED <<st, yes>>
  /\ UNCHANGED <<door, sent, says, line>>

\* The listener wakes and its Claude receives the words with the phrase. It may
\* miss, so this may never happen. After the phrase alone it usually sends Claude
\* nothing; a noise after it can still pass "First mate." on, so that is allowed.
Wakes(r) == /\ VOICE # "none" /\ req[r].how \in {"spoken", "dictated"}
            /\ "voice" \notin heard[r]
            /\ heard' = [heard EXCEPT ![r] = @ \cup {"voice"}]
            /\ UNCHANGED <<door, req, st, yes, sent, says, line>>

\* Claude starts /firstmate or roj's handoff for the request.
Pick(r, s, t) ==
  /\ s \in heard[r] /\ st[r][<<s, t>>] = "idle" /\ Started(r, s) < PICKS
  /\ t = "roj" => ROJ
  /\ t = "fm" => FM \in {"phrase", "askFirst"}
  /\ IF s = "voice" /\ GATE
     THEN Set(r, <<s, t>>, IF VOICE = "login" THEN "stopped" ELSE "typing")
     ELSE IF t = "roj"
          THEN Set(r, <<s, t>>, IF ~door THEN "stopped" ELSE IF ROJASKS THEN "asking" ELSE "ready")
          ELSE Set(r, <<s, t>>, IF FM = "askFirst" THEN "asking"
                                ELSE IF CHATASKS THEN "typing" ELSE "ready")
  /\ UNCHANGED <<door, req, heard, yes, sent, says, line>>

\* A permission question for one route: the typed or clicked answer is for it alone.
Permission(r, x, ok) ==
  /\ st[r][x] = "typing"
  /\ Set(r, x, IF ~ok THEN "stopped" ELSE IF x[2] = "roj" /\ ~door THEN "stopped" ELSE "ready")
  /\ yes' = [yes EXCEPT ![r][x] = ok]
  /\ UNCHANGED <<door, req, heard, sent, says, line>>

\* A yes in the chat answers one or both of the questions open there about these words.
Answer(r, s, ok) ==
  LET open == {x \in Routes : x[1] = s /\ st[r][x] = "asking"} IN
  /\ open # {}
  /\ \E A \in SUBSET open :
       /\ A # {}
       /\ st' = [st EXCEPT ![r] = [x \in Routes |->
                  IF x \notin A THEN @[x] ELSE IF ok THEN "ready" ELSE "stopped"]]
       /\ yes' = [yes EXCEPT ![r] = [x \in Routes |-> IF x \in A THEN ok ELSE @[x]]]
  /\ UNCHANGED <<door, req, heard, sent, says, line>>

Other(x) == <<x[1], IF x[2] = "fm" THEN "roj" ELSE "fm">>
RojHasIt(r, s) == st[r][<<s, "roj">>] \notin {"idle", "stopped"}

\* Reasons in a skill's own text not to send now.
StepsAside(r, x) ==
  \/ TWICE \in {"fm", "both"} /\ x[2] = "fm" /\ sent[r][Other(x)] > 0
  \* roj cannot tell whether a say with no reply arrived, so any try stops it.
  \/ TWICE = "both" /\ x[2] = "roj" /\ says[r][Other(x)] > 0
  \/ FM = "askFirst" /\ x[2] = "fm" /\ RojHasIt(r, x[1])
  \/ x[2] = "fm" /\ req[r].what = "wakeOnly"     \* no words: it lists, never sends

Leave(r, x) == /\ st[r][x] \in {"ready", "begun"} /\ StepsAside(r, x)
               /\ Set(r, x, IF st[r][x] = "begun" THEN "sent" ELSE "stopped")
               /\ UNCHANGED <<door, req, heard, yes, sent, says, line>>

\* roj handoff begin: refused while the door is shut, else a line before the send.
Begin(r, s) ==
  LET x == <<s, "roj">> IN
  /\ st[r][x] = "ready" /\ ~StepsAside(r, x)
  /\ IF door THEN Set(r, x, "begun") /\ line' = [line EXCEPT ![r][s] = "started"]
             ELSE Set(r, x, "stopped") /\ UNCHANGED line
  /\ UNCHANGED <<door, req, heard, yes, sent, says>>

\* infinitary-axi say: arrives with a reply, arrives and looks failed, or fails.
Say(r, x) ==
  /\ st[r][x] = (IF x[2] = "roj" THEN "begun" ELSE "ready")
  /\ ~StepsAside(r, x)
  /\ says[r][x] < MaxSays
  /\ says' = [says EXCEPT ![r][x] = @ + 1]
  /\ \E arrives \in (IF door THEN BOOLEAN ELSE {FALSE}), reply \in BOOLEAN :
       /\ reply => arrives
       /\ sent' = [sent EXCEPT ![r][x] = IF arrives THEN @ + 1 ELSE @]
       /\ Set(r, x, IF reply THEN "sent" ELSE IF x[2] = "fm" THEN "stopped" ELSE "unsure")
  /\ UNCHANGED <<door, req, heard, yes, line>>

\* After a failed say roj reads card list, while the door is open, before it sends again.
ReadCards(r, s) ==
  LET x == <<s, "roj">> IN
  /\ st[r][x] = "unsure" /\ door
  /\ Set(r, x, IF Got(r) > 0 THEN "sent" ELSE "begun")
  /\ UNCHANGED <<door, req, heard, yes, sent, says, line>>

Record(r, s) == /\ st[r][<<s, "roj">>] = "sent" /\ line[r][s] = "started"
                /\ line' = [line EXCEPT ![r][s] = "done"]
                /\ UNCHANGED <<door, req, heard, st, yes, sent, says>>

Next ==
  \/ DoorFlips
  \/ \E r \in Reqs :
       \/ \E how \in {"slash", "typed", "spoken", "dictated"},
             what \in {"asks", "mentions", "wakeOnly"} : Request(r, how, what)
       \/ Wakes(r)
       \/ \E s \in Sessions : Begin(r, s) \/ ReadCards(r, s) \/ Record(r, s)
       \/ \E s \in Sessions, t \in Tools : Pick(r, s, t)
       \/ \E s \in Sessions, ok \in BOOLEAN : Answer(r, s, ok)
       \/ \E x \in Routes : Say(r, x) \/ Leave(r, x) \/ \E ok \in BOOLEAN : Permission(r, x, ok)

Spec == Init /\ [][Next]_vars

Once == \A r \in Reqs : Got(r) <= 1
AskOrYes == \A r \in Reqs, x \in Routes :
              sent[r][x] > 0 => yes[r][x] \/ (req[r].what = "asks" /\ x[1] = "chat")
RojYes == \A r \in Reqs, x \in Routes : sent[r][x] > 0 => yes[r][x]
VoiceTyped == \A r \in Reqs, t \in Tools :
                sent[r][<<"voice", t>>] > 0 => yes[r][<<"voice", t>>]
RojLine == \A r \in Reqs, s \in Sessions : sent[r][<<s, "roj">>] > 0 => line[r][s] # "none"

\* Probes: each must be reported as broken, or the spec shows nothing.
NeverSent == \A r \in Reqs : Got(r) = 0
NeverRojSent == \A r \in Reqs : sent[r][<<"chat", "roj">>] = 0
NeverFmSent == \A r \in Reqs : sent[r][<<"chat", "fm">>] = 0
NeverVoiceSent == \A r \in Reqs, t \in Tools : sent[r][<<"voice", t>>] = 0
=============================================================================
