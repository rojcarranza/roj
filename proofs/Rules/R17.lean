/-
R17: No title, link or text of a ticket reaches the journal, a shared store or the project.

A design proof: it is about the definitions below, written from TUL-7 in docs/PRD.md, "The journal"
and "roj ticket" in docs/tech-spec.md and ADR-0056. proofs/cases/R17.sh gives the same commands to
the shipped program, so a difference between the two shows.

It follows one planned run whose first step reads tickets. "Reaches" is said as: put any other
words in place of what Jira says, and the files are the same to the letter. The run's own file is
among them, though the rule does not ask for it: the step keeps the keys and nothing else.

Covers tickets.rs, tickets/ and, in commands/, ticket.rs, run.rs (which counts the call), ledger.rs
(step) and route.rs; and process.rs, which holds an answer in memory only.

Left out: words that a person or an agent types as a need, a plan, a note or a reason for skipping
a step, which Roj cannot tell from its own; the skill tells the agent to put nothing of a ticket
there. A key is no text of a ticket: the rule lets the run keep it.
-/

namespace TicketText

/-- What Jira, or jira-cli for it, says of a ticket: its title, links, description and comments. -/
abbrev Words := String

/-- The run's newest snapshot in a journal. -/
structure Line where
  need : String
  skills : List String := []
  tools : Nat := 0
  outcome : String := "started"
  note : Option String := none
  deriving DecidableEq, Repr

inductive Store where
  | machine | sync | project
  deriving DecidableEq

/-- The journal on this computer, the project's own, and the repository that a synced profile
pushes to. -/
inductive Place where
  | journal | project | remote
  deriving DecidableEq

structure State where
  store : Store
  files : Place → Option Line := fun _ => none
  /-- What the ticket step keeps in the run's own file, on this computer only. -/
  kept : List String := []
  /-- The step is under way. -/
  reading : Bool := true
  ended : Bool := false

/-- A ticket in Jira's list. Its key comes from Jira, so it can hold any word at all. -/
structure Found where
  key : String
  words : Words

inductive Command where
  /-- `roj ticket read <key> --run <id> --comments 9`, which prints the ticket. -/
  | read (key : String) (words : Words)
  /-- The same, where Jira answers with an error in its own words. -/
  | fail (key : String) (words : Words)
  /-- `roj ticket sprint --run <id>`, which prints the list. -/
  | sprint (found : List Found)
  /-- `roj ledger step <id> 1 --state done`, or the same with `--proof <words of a ticket>`. -/
  | finish (proof : Option Words)
  /-- `roj load <skill> --run <id>` -/
  | load (skill : String)
  /-- `roj done --run <id> --outcome partial --note <note>` -/
  | done (note : String)
  /-- `roj sync` -/
  | sync

def need := "plan the payroll export"

def home (s : State) : Place := if s.store = .project then .project else .journal

def write (s : State) (change : Line → Line) : State :=
  let line := change ((s.files (home s)).getD { need })
  { s with files := fun p => if p = home s then some line else s.files p }

def push (s : State) : State :=
  if s.store = .sync then
    { s with files := fun p => if p = .remote then s.files .journal else s.files p }
  else s

def withSkill (l : Line) (skill : String) : Line :=
  { l with skills := if skill ∈ l.skills then l.skills else l.skills ++ [skill] }

def counted (s : State) : State := write s (fun l => { l with tools := l.tools + 1 })

/-- Letters, digits and underscores that start with a letter, a hyphen and a number. -/
def isKey (word : String) : Bool :=
  let letter (c : Char) := ('A' ≤ c && c ≤ 'Z') || ('a' ≤ c && c ≤ 'z')
  let digit (c : Char) := '0' ≤ c && c ≤ '9'
  let project := word.toList.takeWhile (· != '-')
  let number := (word.toList.dropWhile (· != '-')).drop 1
  project.head?.any letter && project.all (fun c => letter c || digit c || c == '_') &&
    !number.isEmpty && number.all digit

/-- Adds a line to what the step keeps, once. -/
def keep (s : State) (line : String) : State :=
  { s with kept := if line ∈ s.kept then s.kept else s.kept ++ [line] }

def keysOf (found : List Found) : String :=
  let keys := (found.map (·.key)).filter isKey
  if keys.isEmpty then "no tickets" else ", ".intercalate (keys.map (·.map Char.toUpper))

def mayRead (s : State) : Bool := s.reading && !s.ended

/-- One command: what it leaves, or none where it is refused. -/
def give (s : State) : Command → Option State
  | .read key _ =>
    if mayRead s && isKey key then some (keep (counted s) s!"read: {key.map Char.toUpper}")
    else none
  | .fail key _ => if mayRead s && isKey key then some (counted s) else none
  | .sprint found => if mayRead s then some (keep (counted s) s!"sprint: {keysOf found}") else none
  | .finish none => if s.ended then none else some { s with reading := false }
  | .finish (some _) => none
  | .load skill => some (write s (withSkill · skill))
  | .done note =>
    some (push { write s (fun l => { l with outcome := "partial", note := some note }) with
      ended := true })
  | .sync => some (push s)

def after (s : State) (c : Command) : State := (give s c).getD s

def afterAll (store : Store) (commands : List Command) : State :=
  commands.foldl after { store }

/-- The same commands, to a Jira that says something else of the same tickets. -/
def Command.withWords (f : Words → Words) : Command → Command
  | .read key words => .read key (f words)
  | .fail key words => .fail key (f words)
  | .sprint found => .sprint (found.map fun t => { t with words := f t.words })
  | .finish proof => .finish (proof.map f)
  | c => c

/-! ## The proof -/

theorem keysOf_withWords (f : Words → Words) (found : List Found) :
    keysOf (found.map fun t => { t with words := f t.words }) = keysOf found := by
  have same : ((found.map fun t => ({ t with words := f t.words } : Found)).map (·.key)) =
      found.map (·.key) := by
    rw [List.map_map]; rfl
  unfold keysOf
  rw [same]

theorem give_withWords (f s c) : give s (c.withWords f) = give s c := by
  cases c with
  | sprint found => simp only [Command.withWords, give, keysOf_withWords]
  | finish proof => cases proof <;> rfl
  | _ => rfl

theorem foldl_withWords (f) (cs : List Command) :
    ∀ s, (cs.map (·.withWords f)).foldl after s = cs.foldl after s := by
  induction cs with
  | nil => intro s; rfl
  | cons c cs ih =>
    intro s
    simp only [List.map, List.foldl, after, give_withWords]
    exact ih _

end TicketText

open TicketText in
/-- Whatever Jira says of the tickets, the same commands leave the same journal, the same project,
the same shared repository and the same lines in the run's own file. -/
theorem R17 (store : Store) (commands : List Command) (f : Words → Words) :
    (afterAll store (commands.map (·.withWords f))).files = (afterAll store commands).files ∧
      (afterAll store (commands.map (·.withWords f))).kept = (afterAll store commands).kept := by
  unfold afterAll
  rw [foldl_withWords]
  exact ⟨rfl, rfl⟩
