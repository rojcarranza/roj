---- MODULE RojSetup_TTrace_1797702858 ----
EXTENDS Sequences, TLCExt, Toolbox, RojSetup, Naturals, TLC

_expression ==
    LET RojSetup_TEExpression == INSTANCE RojSetup_TEExpression
    IN RojSetup_TEExpression!expression
----

_trace ==
    LET RojSetup_TETrace == INSTANCE RojSetup_TETrace
    IN RojSetup_TETrace!trace
----

_inv ==
    ~(
        TLCGet("level") = Len(_TETrace)
        /\
        doneOnce = (FALSE)
        /\
        pc = ([s1 |-> "start", s2 |-> "idle"])
        /\
        edited = ({"mine2", "other2"})
        /\
        seenInstr = ([s1 |-> {"mine1", "mine2"}, s2 |-> {}])
        /\
        manifest = (TRUE)
        /\
        skill = (TRUE)
        /\
        instr = ([lines |-> {"mine1", "mine2"}, starts |-> 0, link |-> TRUE])
        /\
        seenMcp = ([s1 |-> {"other1"}, s2 |-> {}])
        /\
        mcp = ({"other1", "roj"})
        /\
        crew = (TRUE)
    )
----

_init ==
    /\ crew = _TETrace[1].crew
    /\ mcp = _TETrace[1].mcp
    /\ skill = _TETrace[1].skill
    /\ pc = _TETrace[1].pc
    /\ seenInstr = _TETrace[1].seenInstr
    /\ manifest = _TETrace[1].manifest
    /\ edited = _TETrace[1].edited
    /\ instr = _TETrace[1].instr
    /\ seenMcp = _TETrace[1].seenMcp
    /\ doneOnce = _TETrace[1].doneOnce
----

_next ==
    /\ \E i,j \in DOMAIN _TETrace:
        /\ \/ /\ j = i + 1
              /\ i = TLCGet("level")
        /\ crew  = _TETrace[i].crew
        /\ crew' = _TETrace[j].crew
        /\ mcp  = _TETrace[i].mcp
        /\ mcp' = _TETrace[j].mcp
        /\ skill  = _TETrace[i].skill
        /\ skill' = _TETrace[j].skill
        /\ pc  = _TETrace[i].pc
        /\ pc' = _TETrace[j].pc
        /\ seenInstr  = _TETrace[i].seenInstr
        /\ seenInstr' = _TETrace[j].seenInstr
        /\ manifest  = _TETrace[i].manifest
        /\ manifest' = _TETrace[j].manifest
        /\ edited  = _TETrace[i].edited
        /\ edited' = _TETrace[j].edited
        /\ instr  = _TETrace[i].instr
        /\ instr' = _TETrace[j].instr
        /\ seenMcp  = _TETrace[i].seenMcp
        /\ seenMcp' = _TETrace[j].seenMcp
        /\ doneOnce  = _TETrace[i].doneOnce
        /\ doneOnce' = _TETrace[j].doneOnce

\* Uncomment the ASSUME below to write the states of the error trace
\* to the given file in Json format. Note that you can pass any tuple
\* to `JsonSerialize`. For example, a sub-sequence of _TETrace.
    \* ASSUME
    \*     LET J == INSTANCE Json
    \*         IN J!JsonSerialize("RojSetup_TTrace_1797702858.json", _TETrace)

=============================================================================

 Note that you can extract this module `RojSetup_TEExpression`
  to a dedicated file to reuse `expression` (the module in the 
  dedicated `RojSetup_TEExpression.tla` file takes precedence 
  over the module `RojSetup_TEExpression` below).

---- MODULE RojSetup_TEExpression ----
EXTENDS Sequences, TLCExt, Toolbox, RojSetup, Naturals, TLC

expression == 
    [
        \* To hide variables of the `RojSetup` spec from the error trace,
        \* remove the variables below.  The trace will be written in the order
        \* of the fields of this record.
        crew |-> crew
        ,mcp |-> mcp
        ,skill |-> skill
        ,pc |-> pc
        ,seenInstr |-> seenInstr
        ,manifest |-> manifest
        ,edited |-> edited
        ,instr |-> instr
        ,seenMcp |-> seenMcp
        ,doneOnce |-> doneOnce
        
        \* Put additional constant-, state-, and action-level expressions here:
        \* ,_stateNumber |-> _TEPosition
        \* ,_crewUnchanged |-> crew = crew'
        
        \* Format the `crew` variable as Json value.
        \* ,_crewJson |->
        \*     LET J == INSTANCE Json
        \*     IN J!ToJson(crew)
        
        \* Lastly, you may build expressions over arbitrary sets of states by
        \* leveraging the _TETrace operator.  For example, this is how to
        \* count the number of times a spec variable changed up to the current
        \* state in the trace.
        \* ,_crewModCount |->
        \*     LET F[s \in DOMAIN _TETrace] ==
        \*         IF s = 1 THEN 0
        \*         ELSE IF _TETrace[s].crew # _TETrace[s-1].crew
        \*             THEN 1 + F[s-1] ELSE F[s-1]
        \*     IN F[_TEPosition - 1]
    ]

=============================================================================



Parsing and semantic processing can take forever if the trace below is long.
 In this case, it is advised to uncomment the module below to deserialize the
 trace from a generated binary file.

\*
\*---- MODULE RojSetup_TETrace ----
\*EXTENDS IOUtils, RojSetup, TLC
\*
\*trace == IODeserialize("RojSetup_TTrace_1797702858.bin", TRUE)
\*
\*=============================================================================
\*

---- MODULE RojSetup_TETrace ----
EXTENDS RojSetup, TLC

trace == 
    <<
    ([doneOnce |-> FALSE,pc |-> [s1 |-> "idle", s2 |-> "idle"],edited |-> {},seenInstr |-> [s1 |-> {}, s2 |-> {}],manifest |-> FALSE,skill |-> FALSE,instr |-> [lines |-> {"mine1"}, starts |-> 0, link |-> TRUE],seenMcp |-> [s1 |-> {}, s2 |-> {}],mcp |-> {"other1"},crew |-> FALSE]),
    ([doneOnce |-> FALSE,pc |-> [s1 |-> "idle", s2 |-> "idle"],edited |-> {"mine2"},seenInstr |-> [s1 |-> {}, s2 |-> {}],manifest |-> FALSE,skill |-> FALSE,instr |-> [lines |-> {"mine1", "mine2"}, starts |-> 0, link |-> TRUE],seenMcp |-> [s1 |-> {}, s2 |-> {}],mcp |-> {"other1"},crew |-> FALSE]),
    ([doneOnce |-> FALSE,pc |-> [s1 |-> "manifest", s2 |-> "idle"],edited |-> {"mine2"},seenInstr |-> [s1 |-> {"mine1", "mine2"}, s2 |-> {}],manifest |-> FALSE,skill |-> FALSE,instr |-> [lines |-> {"mine1", "mine2"}, starts |-> 0, link |-> TRUE],seenMcp |-> [s1 |-> {"other1"}, s2 |-> {}],mcp |-> {"other1"},crew |-> FALSE]),
    ([doneOnce |-> FALSE,pc |-> [s1 |-> "manifest", s2 |-> "idle"],edited |-> {"mine2", "other2"},seenInstr |-> [s1 |-> {"mine1", "mine2"}, s2 |-> {}],manifest |-> FALSE,skill |-> FALSE,instr |-> [lines |-> {"mine1", "mine2"}, starts |-> 0, link |-> TRUE],seenMcp |-> [s1 |-> {"other1"}, s2 |-> {}],mcp |-> {"other1", "other2"},crew |-> FALSE]),
    ([doneOnce |-> FALSE,pc |-> [s1 |-> "hosts", s2 |-> "idle"],edited |-> {"mine2", "other2"},seenInstr |-> [s1 |-> {"mine1", "mine2"}, s2 |-> {}],manifest |-> TRUE,skill |-> FALSE,instr |-> [lines |-> {"mine1", "mine2"}, starts |-> 0, link |-> TRUE],seenMcp |-> [s1 |-> {"other1"}, s2 |-> {}],mcp |-> {"other1", "other2"},crew |-> FALSE]),
    ([doneOnce |-> FALSE,pc |-> [s1 |-> "crew", s2 |-> "idle"],edited |-> {"mine2", "other2"},seenInstr |-> [s1 |-> {"mine1", "mine2"}, s2 |-> {}],manifest |-> TRUE,skill |-> TRUE,instr |-> [lines |-> {"mine1", "mine2"}, starts |-> 0, link |-> TRUE],seenMcp |-> [s1 |-> {"other1"}, s2 |-> {}],mcp |-> {"other1", "other2"},crew |-> FALSE]),
    ([doneOnce |-> FALSE,pc |-> [s1 |-> "mcp", s2 |-> "idle"],edited |-> {"mine2", "other2"},seenInstr |-> [s1 |-> {"mine1", "mine2"}, s2 |-> {}],manifest |-> TRUE,skill |-> TRUE,instr |-> [lines |-> {"mine1", "mine2"}, starts |-> 0, link |-> TRUE],seenMcp |-> [s1 |-> {"other1"}, s2 |-> {}],mcp |-> {"other1", "other2"},crew |-> TRUE]),
    ([doneOnce |-> FALSE,pc |-> [s1 |-> "start", s2 |-> "idle"],edited |-> {"mine2", "other2"},seenInstr |-> [s1 |-> {"mine1", "mine2"}, s2 |-> {}],manifest |-> TRUE,skill |-> TRUE,instr |-> [lines |-> {"mine1", "mine2"}, starts |-> 0, link |-> TRUE],seenMcp |-> [s1 |-> {"other1"}, s2 |-> {}],mcp |-> {"other1", "roj"},crew |-> TRUE])
    >>
----


=============================================================================

---- CONFIG RojSetup_TTrace_1797702858 ----
CONSTANTS
    FIX = FALSE
    Runs = { "s1" , "s2" }

INVARIANT
    _inv

CHECK_DEADLOCK
    \* CHECK_DEADLOCK off because of PROPERTY or INVARIANT above.
    FALSE

INIT
    _init

NEXT
    _next

CONSTANT
    _TETrace <- _trace

ALIAS
    _expression
=============================================================================
\* Generated on Sat Dec 19 18:54:19 CET 2026