/-
R12: No title, link or text of a wiki page reaches the journal, a shared store or the project.

A design proof: it is about the definitions below, written from docs/tech-spec.md ("The journal"),
RTE-6 in docs/PRD.md, ADR-0046 and ADR-0047. proofs/cases/R12.sh gives the same commands to the
shipped program, so a difference between the two shows.

It follows one planned run whose first step searches the company's wiki, in a profile that also has
a wiki of its own. "Reaches" is said as: put any other pages in place of the ones that were found
and read, and the files are the same to the letter.

Covers journal.rs and, in commands/, run.rs (record), ledger.rs (step), load.rs, route.rs and
done.rs; wiki.rs, where a search or a read writes nothing; and what sync.rs pushes of a journal.

Left out: words that a person or an agent types as a need or a note, which Roj cannot tell from its
own. The skill tells the agent to put nothing of a page there. Also left out are the lines of a
Confluence copy, which are for a repository made for them (rule R13), and a skill's own files in
Roj's store, where a page that somebody quoted in a skill stays.
-/

namespace PageText

/-- The title, link or text of a wiki page. Only commands that find or read a page bring one, and
a load, which prints a skill whose text may quote a page. -/
abbrev Page := String

/-- The two words that say how a look into a wiki went. -/
inductive Word where
  | hit | miss
  deriving DecidableEq, Repr

/-- The run's newest snapshot in a journal. -/
structure Line where
  need : String
  skills : List String := []
  tools : Nat := 0
  outcome : String := "started"
  lookup : Option Word := none
  wiki : Option Word := none
  note : Option String := none
  deriving DecidableEq, Repr

/-- Where the profile keeps its journal. -/
inductive Store where
  | machine | sync | project
  deriving DecidableEq

/-- The files the rule is about: the journal on this computer, the project's own, and the
repository that a synced profile pushes to. -/
inductive Place where
  | journal | project | remote
  deriving DecidableEq

inductive Search where
  | running | ended (word : Word) | dropped
  deriving DecidableEq

structure State where
  store : Store
  files : Place → Option Line := fun _ => none
  /-- The run's own file, on this computer only: what the search printed, or named at its end. -/
  kept : List Page := []
  search : Search := .running
  ended : Bool := false

inductive Command where
  /-- `roj run --run <id> --step 1 <wiki tool>`, which prints a page. -/
  | find (page : Page)
  /-- `roj ledger step <id> 1 --state done --lookup <word> --proof <title and link>` -/
  | finish (word : Word) (page : Page)
  /-- `roj wiki read`, `roj wiki search` or `roj route`, which print a page of the own wiki. -/
  | read (page : Page)
  /-- `roj load <skill> --run <id>`, which prints the skill's text. -/
  | load (skill : String) (text : Page)
  /-- `roj done --run <id> --outcome partial --note <note>`, with `--wiki <word>` or without. -/
  | done (wiki : Option Word) (note : String)
  /-- `roj sync` -/
  | sync

def need := "the payroll export fails"

def home (s : State) : Place := if s.store = .project then .project else .journal

def write (s : State) (change : Line → Line) : State :=
  let line := change ((s.files (home s)).getD { need })
  { s with files := fun p => if p = home s then some line else s.files p }

def push (s : State) : State :=
  if s.store = .sync then
    { s with files := fun p => if p = .remote then s.files .journal else s.files p }
  else s

def word? : Search → Option Word
  | .ended w => some w
  | _ => none

def withSkill (l : Line) (skill : String) : Line :=
  { l with skills := if skill ∈ l.skills then l.skills else l.skills ++ [skill] }

/-- A run that ends before its search did drops what the search printed. -/
def stop (s : State) : State :=
  if s.search = .running then { s with search := .dropped, kept := [] } else s

def record (s : State) (wiki : Option Word) (note : String) : State :=
  { write s (fun l => { l with
      outcome := "partial", lookup := word? s.search, wiki := wiki.or l.wiki, note := some note })
    with ended := true }

/-- One command: what it leaves, or none where it is refused. -/
def give (s : State) : Command → Option State
  | .find page =>
    if s.search = .running ∧ s.ended = false then
      some { write s (fun l => { l with tools := l.tools + 1 }) with kept := s.kept ++ [page] }
    else none
  | .finish word page =>
    if (s.search = .running ∨ s.search = .ended word) ∧ s.ended = false then
      some { write s (fun l => { l with lookup := some word }) with
        kept := [page], search := .ended word }
    else none
  | .read _ => some s
  | .load skill _ => some (write s (withSkill · skill))
  | .done wiki note => some (push (record (stop s) wiki note))
  | .sync => some (push s)

def after (s : State) (c : Command) : State := (give s c).getD s

def afterAll (store : Store) (commands : List Command) : State :=
  commands.foldl after { store }

/-- The same commands, on a wiki whose pages say something else. -/
def Command.withPages (f : Page → Page) : Command → Command
  | .find page => .find (f page)
  | .finish word page => .finish word (f page)
  | .read page => .read (f page)
  | .load skill text => .load skill (f text)
  | c => c

/-! ## The proof -/

def swapped (f : Page → Page) (s : State) : State := { s with kept := s.kept.map f }

theorem push_swapped (f s) : push (swapped f s) = swapped f (push s) := by
  by_cases h : s.store = .sync
  · have h' : (swapped f s).store = .sync := h
    unfold push; rw [ite_eq_left h, ite_eq_left h']; rfl
  · have h' : ¬(swapped f s).store = .sync := h
    unfold push; rw [ite_eq_right h, ite_eq_right h']

theorem stop_swapped (f s) : stop (swapped f s) = swapped f (stop s) := by
  by_cases h : s.search = .running
  · have h' : (swapped f s).search = .running := h
    unfold stop; rw [ite_eq_left h, ite_eq_left h']; rfl
  · have h' : ¬(swapped f s).search = .running := h
    unfold stop; rw [ite_eq_right h, ite_eq_right h']

theorem give_swapped (f s c) : give (swapped f s) (c.withPages f) = (give s c).map (swapped f) := by
  cases c with
  | find page =>
    simp only [give, Command.withPages]
    by_cases h : s.search = .running ∧ s.ended = false
    · have h' : (swapped f s).search = .running ∧ (swapped f s).ended = false := h
      rw [ite_eq_left h, ite_eq_left h']
      simp only [Option.map_some, swapped, List.map_append]
      rfl
    · have h' : ¬((swapped f s).search = .running ∧ (swapped f s).ended = false) := h
      rw [ite_eq_right h, ite_eq_right h']
      rfl
  | finish word page =>
    simp only [give, Command.withPages]
    by_cases h : (s.search = .running ∨ s.search = .ended word) ∧ s.ended = false
    · have h' : ((swapped f s).search = .running ∨ (swapped f s).search = .ended word) ∧
          (swapped f s).ended = false := h
      rw [ite_eq_left h, ite_eq_left h']
      rfl
    · have h' : ¬(((swapped f s).search = .running ∨ (swapped f s).search = .ended word) ∧
          (swapped f s).ended = false) := h
      rw [ite_eq_right h, ite_eq_right h']
      rfl
  | read page => rfl
  | load skill text => rfl
  | sync => exact congrArg some (push_swapped f s)
  | done wiki note =>
    show some (push (record (stop (swapped f s)) wiki note)) = _
    rw [stop_swapped]
    exact congrArg some (push_swapped f (record (stop s) wiki note))

theorem after_swapped (f s c) : after (swapped f s) (c.withPages f) = swapped f (after s c) := by
  unfold after
  rw [give_swapped]
  cases give s c <;> rfl

theorem foldl_swapped (f) (cs : List Command) :
    ∀ s, (cs.map (·.withPages f)).foldl after (swapped f s) = swapped f (cs.foldl after s) := by
  induction cs with
  | nil => intro s; rfl
  | cons c cs ih => intro s; simp only [List.map, List.foldl, after_swapped, ih]

end PageText

open PageText in
/-- Whatever the pages say, the same commands leave the same journal, the same project and the
same shared repository. -/
theorem R12 (store : Store) (commands : List Command) (f : Page → Page) :
    (afterAll store (commands.map (·.withPages f))).files = (afterAll store commands).files := by
  have h := congrArg State.files (foldl_swapped f commands { store })
  exact h
