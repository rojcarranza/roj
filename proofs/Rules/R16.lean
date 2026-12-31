/-
R16: A `roj ticket` command sends Jira nothing but one of its two reads: one ticket by its key, or
your tickets in the open sprints.

A design proof: it is about the definitions below, written from TUL-7 in docs/PRD.md, "roj ticket"
in docs/tech-spec.md and ADR-0056. proofs/cases/R16.sh gives the same commands to the shipped
program, so a difference between the two shows.

It follows one plan whose first step has the job `ticket`, and every command that could start the
registered program under that step: the two of `roj ticket`, `roj run` with any arguments, and
`roj check`. `asked` says what jira-cli 1.7.0 does with the arguments it is started with, from its
own source: a word that begins with a hyphen is a flag, and a bare number gets a project that
jira-cli chooses.

Covers tickets.rs (`Key`, `Read`) and, in commands/, ticket.rs, run.rs, check.rs and ledger.rs for
a ticket step; the program's command line for `roj ticket`; and process.rs, which starts the
program with nothing to read.

Left out: a plan step that is no ticket step, under whose own yes `roj run` can still start the
program (docs/ARCHITECTURE.md, limit 21); another program registered under the same name; and what
jira-cli sends on its own account, such as its sign-in.
-/

namespace JiraReads

inductive StepState where
  | planned | running | ended
  deriving DecidableEq

/-- The ticket step of the plan, and the person's yes to the plan and to the step. -/
structure Step where
  plan : Bool
  step : Bool
  state : StepState

inductive Command where
  /-- `roj ticket read <typed> --comments <n>` -/
  | read (typed : String) (comments : Nat)
  /-- `roj ticket sprint` -/
  | sprint
  /-- `roj run --step 1 <the tool> <arguments>` -/
  | run (arguments : List String)
  /-- `roj check --step 1` -/
  | check

def letter (c : Char) : Bool := ('A' ≤ c && c ≤ 'Z') || ('a' ≤ c && c ≤ 'z')
def digit (c : Char) : Bool := '0' ≤ c && c ≤ '9'
def plain (c : Char) : Bool := letter c || digit c || c == '_'

/-- Letters, digits and underscores that start with a letter, a hyphen and a number. -/
def isKey (word : List Char) : Bool :=
  let project := word.takeWhile (· != '-')
  let number := (word.dropWhile (· != '-')).drop 1
  project.head?.any letter && project.all plain && !number.isEmpty && number.all digit

def capitals (word : String) : String := word.map Char.toUpper

/-- The key that a person typed, in the capitals Jira writes it in. -/
def key? (typed : String) : Option String :=
  if isKey typed.toList && isKey (capitals typed).toList then some (capitals typed) else none

def mySprint : String :=
  "project is not EMPTY AND assignee = currentUser() AND sprint in openSprints()"

def mayRead (s : Step) : Bool := s.plan && s.step && s.state == .running

/-- What the program is started with, or none where the command starts nothing. -/
def started (s : Step) : Command → Option (List String)
  | .read typed _ => do
    let key ← key? typed
    if mayRead s then some ["issue", "view", key, "--raw"] else none
  | .sprint => if mayRead s then some ["issue", "list", "--raw", "-q", mySprint] else none
  | .run _ => none
  | .check => none

/-- What Jira is asked. -/
inductive Request where
  | ticket (key : String)
  | list (query : String)
  /-- Anything else, a change to a ticket among it. -/
  | other
  deriving DecidableEq

/-- jira-cli's own reading of its arguments. -/
def asked : List String → Request
  | ["issue", "view", key, "--raw"] =>
    if key.toList.head? = some '-' ∨ key.toList.all digit then .other else .ticket key
  | ["issue", "list", "--raw", "-q", query] => .list query
  | _ => .other

/-! ## The proof -/

theorem letter_not_hyphen {c : Char} (h : letter c = true) : c ≠ '-' := by
  intro e; subst e; exact absurd h (by decide)

theorem letter_not_digit {c : Char} (h : letter c = true) : digit c = false := by
  have low : ∀ d : Char, digit d = true → letter d = false := by
    intro d hd
    simp only [digit, letter, Bool.and_eq_true, decide_eq_true_eq, Char.le_def] at *
    simp only [Bool.or_eq_false_iff, Bool.and_eq_false_iff, decide_eq_false_iff_not]
    have h9 : ('9' : Char).val < ('A' : Char).val := by decide
    have h9' : ('9' : Char).val < ('a' : Char).val := by decide
    exact ⟨.inl fun hA => absurd (UInt32.lt_of_le_of_lt hd.2 h9) (UInt32.not_lt.mpr hA),
      .inl fun ha => absurd (UInt32.lt_of_le_of_lt hd.2 h9') (UInt32.not_lt.mpr ha)⟩
  cases hd : digit c with
  | false => rfl
  | true => rw [low c hd] at h; exact absurd h (by decide)

/-- A key starts with a letter, so jira-cli reads it neither as a flag nor as a bare number. -/
theorem key_is_no_flag {word : List Char} (h : isKey word = true) :
    ¬(word.head? = some '-' ∨ word.all digit = true) := by
  cases word with
  | nil => exact absurd h (by decide)
  | cons c rest =>
    have first : letter c = true := by
      simp only [isKey, Bool.and_eq_true] at h
      have hp := h.1.1.1
      simp only [List.takeWhile_cons] at hp
      by_cases e : c = '-'
      · subst e; simp at hp
      · simpa [e] using hp
    intro bad
    cases bad with
    | inl flag => exact letter_not_hyphen first (by simpa using flag)
    | inr number =>
      simp only [List.all_cons, Bool.and_eq_true] at number
      rw [letter_not_digit first] at number
      exact absurd number.1 (by decide)

theorem key?_some {typed key : String} (h : key? typed = some key) :
    isKey typed.toList = true ∧ isKey key.toList = true ∧ key = capitals typed := by
  unfold key? at h
  split at h
  · rename_i both
    simp only [Bool.and_eq_true] at both
    cases h
    exact ⟨both.1, both.2, rfl⟩
  · cases h

end JiraReads

open JiraReads in
/-- Whatever a command is given, and wherever the step stands: when the program is started at all,
the step has its yes and Jira is asked for one ticket by the key that was typed, or for your
tickets in the open sprints. -/
theorem R16 (s : Step) (c : Command) (arguments : List String)
    (h : started s c = some arguments) :
    mayRead s = true ∧
      ((∃ typed n, c = .read typed n ∧ isKey typed.toList = true ∧
          asked arguments = .ticket (capitals typed)) ∨
        (c = .sprint ∧ asked arguments = .list mySprint)) := by
  cases c with
  | read typed n =>
    simp only [started, Option.bind_eq_bind, Option.bind_eq_some_iff] at h
    obtain ⟨key, hk, h⟩ := h
    split at h
    · rename_i may
      cases h
      obtain ⟨typedKey, isKey', same⟩ := key?_some hk
      refine ⟨may, .inl ⟨typed, n, rfl, typedKey, ?_⟩⟩
      simp only [asked, ite_eq_right (key_is_no_flag isKey')]
      rw [same]
    · cases h
  | sprint =>
    simp only [started] at h
    split at h
    · rename_i may
      cases h
      exact ⟨may, .inr ⟨rfl, rfl⟩⟩
    · cases h
  | run arguments => cases h
  | check => cases h
