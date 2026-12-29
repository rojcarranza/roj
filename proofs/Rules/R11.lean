/-
R11: A run is recorded only in the profile that made its plan, and one profile's history never
ranks a skill in another.

A design proof: it is about the definitions below, written from docs/tech-spec.md ("The journal",
"A run stays in its profile", `roj load`, `roj done`), ADR-0014 and ADR-0050. proofs/cases/R11.sh gives the
same commands to the shipped program, so a difference between the two shows.

Covers profile.rs (find), journal.rs (read_files, append, latest_in_own), ledger.rs (first_line) and, in commands/,
load.rs, run.rs, ledger.rs (word_for), done.rs and the history that route.rs reads.

Left out: a line that a 1.x build wrote to the wrong journal, since every state here starts from
empty journals, and so a run that two journals have, which is a conflict; `roj sync` and `roj forget`, which move or remove lines and write none (rule R9);
what else orders skills, which is the same whatever the journals hold; and the text of the skill,
which `roj load` prints and writes in no file (rule R12 has it).
-/

namespace Profiles

abbrev Profile := String

inductive Outcome where
  | started | partly | dropped
  deriving DecidableEq, Repr

/-- The newest snapshot of a run; every line is one. -/
structure Line where
  run : Nat
  profile : Profile
  skills : List String := []
  tools : Nat := 0
  outcome : Outcome := .started
  searched : Bool := false
  deriving DecidableEq, Repr

/-- What a run's ledger says that matters here: who planned it, and how far it is. -/
structure Plan where
  profile : Profile
  searched : Bool := false
  ended : Bool := false

/-- A journal's file: a profile's own, or the project's, which keeps every profile's lines. -/
inductive File where
  | own (p : Profile)
  | shared
  deriving DecidableEq

structure State where
  /-- Whether the project says that it keeps the journal. -/
  inProject : Bool
  plans : Nat → Option Plan
  journal : File → List Line
  next : Nat

def fileOf (s : State) (p : Profile) : File := if s.inProject then .shared else .own p

/-- The lines a profile reads, in the order they were written. -/
def lines (s : State) (p : Profile) : List Line :=
  (s.journal (fileOf s p)).filter (·.profile == p)

def latest (s : State) (p : Profile) (run : Nat) : Option Line :=
  ((lines s p).filter (·.run == run)).getLast?

/-- A plan's first line, which only the profile that made the plan gets. -/
def firstLine (s : State) (p : Profile) (run : Nat) : Option Line :=
  match s.plans run with
  | some plan => if plan.profile = p then some { run, profile := p } else none
  | none => none

/-- The line that a load, a tool or a search's word continues: none refuses the command. -/
def continued (s : State) (p : Profile) (run : Nat) : Option Line :=
  match s.plans run with
  | some _ => (firstLine s p run).map ((latest s p run).getD ·)
  | none => latest s p run

/-- What `roj done` continues: the run's own line where the journal has one, else the first. -/
def ending (s : State) (p : Profile) (run : Nat) : Option Line :=
  (latest s p run).or (firstLine s p run)

def append (s : State) (p : Profile) (line : Line) : State :=
  { s with journal := fun f => if f = fileOf s p then s.journal f ++ [line] else s.journal f }

def setPlan (s : State) (run : Nat) (plan : Plan) : State :=
  { s with plans := fun r => if r = run then some plan else s.plans r }

def withSkill (l : Line) (skill : String) : Line :=
  { l with skills := if skill ∈ l.skills then l.skills else l.skills ++ [skill] }

inductive Command where
  /-- `roj ledger new`, and the yes that lets its search start. -/
  | plan
  /-- `roj load <skill>` with no run named, which starts one. -/
  | open (skill : String)
  /-- `roj load <skill> --run <id>` -/
  | load (run : Nat) (skill : String)
  /-- `roj run <tool> --run <id>` -/
  | tool (run : Nat)
  /-- `roj ledger step <id> 1 --state done --lookup hit` -/
  | search (run : Nat)
  /-- `roj done --run <id> --outcome partial|dropped` -/
  | done (run : Nat) (outcome : Outcome)

/-- One command given in profile `p`: what it leaves, or none where it is refused. -/
def give (s : State) (p : Profile) : Command → Option State
  | .plan => some { setPlan s s.next { profile := p } with next := s.next + 1 }
  | .open skill =>
    some { append s p { run := s.next, profile := p, skills := [skill] } with next := s.next + 1 }
  | .load run skill => (continued s p run).map fun l => append s p (withSkill l skill)
  | .tool run => (continued s p run).map fun l => append s p { l with tools := l.tools + 1 }
  | .search run =>
    match s.plans run, continued s p run with
    | some plan, some l =>
      if plan.ended then none
      else some (setPlan (append s p { l with searched := true }) run { plan with searched := true })
    | _, _ => none
  | .done run outcome =>
    (ending s p run).map fun l =>
      match s.plans run with
      | some plan =>
        setPlan (append s p { l with outcome, searched := plan.searched }) run
          { plan with ended := true }
      | none => append s p { l with outcome }

/-- The run a command names. -/
def Command.run : Command → Option Nat
  | .plan | .open _ => none
  | .load run _ | .tool run | .search run | .done run _ => some run

/-- The profile a run names when none is set: its plan's, else the only one of the `known` whose
journal has the run. None or several refuse the command. -/
def found (known : List Profile) (s : State) (run : Nat) : Option Profile :=
  match s.plans run with
  | some plan => some plan.profile
  | none =>
    match known.filter fun p => (latest s p run).isSome with
    | [p] => some p
    | _ => none

/-- The profile a command works in: the one that is set, else the one its run names, else
`default`. -/
def worksIn (known : List Profile) (s : State) : Option Profile × Command → Option Profile
  | (some p, _) => some p
  | (none, c) =>
    match c.run with
    | some run => found known s run
    | none => some "default"

/-- A refused command leaves everything as it was. -/
def after (known : List Profile) (s : State) (typed : Option Profile × Command) : State :=
  ((worksIn known s typed).bind (give s · typed.2)).getD s

def empty (inProject : Bool) : State :=
  { inProject, plans := fun _ => none, journal := fun _ => [], next := 1 }

def afterAll (known : List Profile) (inProject : Bool)
    (typed : List (Option Profile × Command)) : State :=
  typed.foldl (after known) (empty inProject)

/-- What `roj route` knows of a skill in a profile: how many runs used it and how they ended. -/
structure Uses where
  runs : Nat
  partly : Nat
  dropped : Nat
  deriving DecidableEq, Repr

def uses (s : State) (p : Profile) (skill : String) : Uses :=
  let used := (List.range s.next).filterMap (latest s p) |>.filter (skill ∈ ·.skills)
  { runs := used.length
    partly := (used.filter (·.outcome = .partly)).length
    dropped := (used.filter (·.outcome = .dropped)).length }

/-- Every line is of the profile that made its run's plan, in the file that profile writes. -/
def RecordedWherePlanned (s : State) : Prop :=
  ∀ file line, line ∈ s.journal file →
    file = fileOf s line.profile ∧
    ∀ plan, s.plans line.run = some plan → plan.profile = line.profile

/-! ## The proof -/

/-- What every command keeps; runs still to come have no line and no plan. -/
structure Sound (s : State) : Prop where
  recorded : RecordedWherePlanned s
  known : ∀ file line, line ∈ s.journal file → line.run < s.next
  planned : ∀ run, s.next ≤ run → s.plans run = none

theorem latest_mem {s p run l} (h : latest s p run = some l) :
    l ∈ s.journal (fileOf s p) ∧ l.profile = p ∧ l.run = run := by
  have := List.mem_of_getLast? h
  simp [lines] at this
  exact ⟨this.1, this.2.2, this.2.1⟩

theorem firstLine_ok {s p run l} (h : firstLine s p run = some l) :
    l.profile = p ∧ l.run = run ∧ ∃ plan, s.plans run = some plan ∧ plan.profile = p := by
  unfold firstLine at h
  split at h
  · rename_i plan hp
    split at h
    · cases h; exact ⟨rfl, rfl, plan, hp, by assumption⟩
    · cases h
  · cases h

/-- A line a command may write in `p`: its run is known, and planned by `p` or by nobody. -/
def Fits (s : State) (p : Profile) (l : Line) : Prop :=
  l.profile = p ∧ l.run < s.next ∧ ∀ plan, s.plans l.run = some plan → plan.profile = p

theorem latest_fits {s p run l} (hs : Sound s) (h : latest s p run = some l) :
    Fits s p l ∧ l.run = run := by
  obtain ⟨hm, hp, hr⟩ := latest_mem h
  exact ⟨⟨hp, hs.known _ _ hm, fun plan e => ((hs.recorded _ _ hm).2 plan e).trans hp⟩, hr⟩

theorem firstLine_fits {s p run l} (hs : Sound s) (h : firstLine s p run = some l) :
    Fits s p l ∧ l.run = run := by
  obtain ⟨hp, hr, plan, e, hq⟩ := firstLine_ok h
  subst hr
  refine ⟨⟨hp, ?_, fun plan' e' => ?_⟩, rfl⟩
  · by_cases hlt : l.run < s.next
    · exact hlt
    · rw [hs.planned _ (Nat.le_of_not_lt hlt)] at e; cases e
  · rw [e] at e'; cases e'; exact hq

theorem ending_fits {s p run l} (hs : Sound s) (h : ending s p run = some l) :
    Fits s p l ∧ l.run = run := by
  unfold ending at h
  cases hl : latest s p run with
  | some l' => rw [hl] at h; cases h; exact latest_fits hs hl
  | none => rw [hl] at h; exact firstLine_fits hs h

theorem continued_fits {s p run l} (hs : Sound s) (h : continued s p run = some l) :
    Fits s p l ∧ l.run = run := by
  unfold continued at h
  split at h
  · cases hf : firstLine s p run with
    | none => rw [hf] at h; cases h
    | some f =>
      rw [hf] at h
      cases hl : latest s p run with
      | some l' => rw [hl] at h; cases h; exact latest_fits hs hl
      | none => rw [hl] at h; cases h; exact firstLine_fits hs hf
  · exact latest_fits hs h

theorem append_sound {s p l} (hs : Sound s) (h : Fits s p l) : Sound (append s p l) := by
  obtain ⟨hp, hr, hplan⟩ := h
  have split_mem : ∀ {file line}, line ∈ (append s p l).journal file →
      line ∈ s.journal file ∨ (line = l ∧ file = fileOf s p) := by
    intro file line hm
    simp only [append] at hm
    split at hm
    · rcases List.mem_append.mp hm with h | h
      · exact .inl h
      · exact .inr ⟨by simpa using h, by assumption⟩
    · exact .inl hm
  refine ⟨fun file line hm => ?_, fun file line hm => ?_, hs.planned⟩
  · rcases split_mem hm with h | ⟨rfl, rfl⟩
    · exact hs.recorded _ _ h
    · subst hp; exact ⟨rfl, hplan⟩
  · rcases split_mem hm with h | ⟨rfl, _⟩
    · exact hs.known _ _ h
    · exact hr

/-- A plan that moves on stays its maker's. -/
theorem setPlan_sound {s run old new} (hs : Sound s) (h : s.plans run = some old)
    (same : new.profile = old.profile) : Sound (setPlan s run new) := by
  refine ⟨fun file line hm => ⟨(hs.recorded _ _ hm).1, fun plan e => ?_⟩, hs.known, fun r hr => ?_⟩
  · simp only [setPlan] at e
    split at e
    · rename_i hr
      cases e
      exact same.trans ((hs.recorded _ _ hm).2 old (hr ▸ h))
    · exact (hs.recorded _ _ hm).2 plan e
  · simp only [setPlan]
    split
    · rename_i hrun; subst hrun; rw [hs.planned _ hr] at h; cases h
    · exact hs.planned _ hr

theorem give_sound {s p c s'} (hs : Sound s) (h : give s p c = some s') : Sound s' := by
  cases c with
  | plan =>
    cases h
    refine ⟨fun file line hm => ⟨(hs.recorded _ _ hm).1, fun plan e => ?_⟩,
      fun file line hm => Nat.lt_succ_of_lt (hs.known _ _ hm), fun r hr => ?_⟩
    · have : line.run ≠ s.next := Nat.ne_of_lt (hs.known _ _ hm)
      simp only [setPlan, this, ite_false] at e
      exact (hs.recorded _ _ hm).2 plan e
    · have : r ≠ s.next := Nat.ne_of_gt hr
      simp only [setPlan, this, ite_false]
      exact hs.planned _ (Nat.le_of_succ_le hr)
  | «open» skill =>
    cases h
    -- The number is taken first, so the new line's run is a known one.
    have hs' : Sound { s with next := s.next + 1 } :=
      ⟨hs.recorded, fun f l hm => Nat.lt_succ_of_lt (hs.known f l hm),
        fun r hr => hs.planned r (Nat.le_of_succ_le hr)⟩
    exact append_sound (s := { s with next := s.next + 1 }) hs'
      ⟨rfl, Nat.lt_succ_self _, fun plan e => by
        have none := hs.planned s.next (Nat.le_refl _)
        simp only at e
        rw [none] at e; cases e⟩
  | load run skill =>
    simp only [give, Option.map_eq_some_iff] at h
    obtain ⟨l, hl, rfl⟩ := h
    exact append_sound hs (continued_fits hs hl).1
  | tool run =>
    simp only [give, Option.map_eq_some_iff] at h
    obtain ⟨l, hl, rfl⟩ := h
    exact append_sound hs (continued_fits hs hl).1
  | search run =>
    simp only [give] at h
    split at h
    · rename_i plan l hp hl
      split at h
      · cases h
      · cases h
        exact setPlan_sound (append_sound hs (continued_fits hs hl).1) hp rfl
    · cases h
  | done run outcome =>
    simp only [give, Option.map_eq_some_iff] at h
    obtain ⟨l, hl, rfl⟩ := h
    split
    · rename_i plan hp
      exact setPlan_sound (append_sound hs (ending_fits hs hl).1) hp rfl
    · exact append_sound hs (ending_fits hs hl).1

theorem after_sound {known s typed} (hs : Sound s) : Sound (after known s typed) := by
  unfold after
  cases h : (worksIn known s typed).bind (give s · typed.2) with
  | none => exact hs
  | some s' =>
    obtain ⟨p, _, hg⟩ := Option.bind_eq_some_iff.mp h
    exact give_sound hs hg

theorem afterAll_sound (known inProject typed) : Sound (afterAll known inProject typed) := by
  have : ∀ (cs : List (Option Profile × Command)) s, Sound s →
      Sound (cs.foldl (after known) s) := by
    intro cs
    induction cs with
    | nil => intro s hs; exact hs
    | cons c cs ih => intro s hs; exact ih _ (after_sound hs)
  exact this typed _ ⟨fun _ _ hm => by simp [empty] at hm, fun _ _ hm => by simp [empty] at hm,
    fun _ _ => rfl⟩

/-- A line of `p` is one that `q` does not read. -/
theorem append_lines {s p q l} (hp : l.profile = p) (hq : p ≠ q) :
    lines (append s p l) q = lines s q := by
  subst hp
  have hq' : q ≠ l.profile := fun e => hq e.symm
  unfold lines append fileOf
  simp only
  split <;> simp [hq, hq']

theorem setPlan_lines {s run plan q} : lines (setPlan s run plan) q = lines s q := rfl

theorem lines_eq_uses {s s' : State} {q} (h : lines s' q = lines s q) (hs : Sound s)
    (hn : s.next ≤ s'.next) (skill) : uses s' q skill = uses s q skill := by
  have hl : latest s' q = latest s q := by funext run; simp only [latest, h]
  -- A run that has no line yet counts nowhere.
  have hr : (List.range s'.next).filterMap (latest s q) = (List.range s.next).filterMap (latest s q) := by
    obtain ⟨k, hk⟩ := Nat.le.dest hn
    rw [← hk, List.range_add, List.filterMap_append]
    have : ((List.range k).map (s.next + ·)).filterMap (latest s q) = [] := by
      rw [List.filterMap_eq_nil_iff]
      intro run hm
      cases hrun : latest s q run with
      | none => rfl
      | some l =>
        obtain ⟨a, _, rfl⟩ := List.mem_map.mp hm
        obtain ⟨⟨_, hlt, _⟩, e⟩ := latest_fits hs hrun
        omega
    rw [this, List.append_nil]
  simp only [uses, hl, hr]

theorem give_lines {s p q c s'} (hs : Sound s) (hq : p ≠ q) (h : give s p c = some s') :
    lines s' q = lines s q ∧ s.next ≤ s'.next := by
  cases c with
  | plan => cases h; exact ⟨rfl, Nat.le_succ _⟩
  | «open» skill =>
    cases h
    exact ⟨append_lines (s := s) (l := { run := s.next, profile := p, skills := [skill] }) rfl hq,
      Nat.le_succ _⟩
  | load run skill =>
    simp only [give, Option.map_eq_some_iff] at h
    obtain ⟨l, hl, rfl⟩ := h
    exact ⟨append_lines (continued_fits hs hl).1.1 hq, Nat.le_refl _⟩
  | tool run =>
    simp only [give, Option.map_eq_some_iff] at h
    obtain ⟨l, hl, rfl⟩ := h
    exact ⟨append_lines (continued_fits hs hl).1.1 hq, Nat.le_refl _⟩
  | search run =>
    simp only [give] at h
    split at h
    · rename_i plan l hp hl
      split at h
      · cases h
      · cases h
        exact ⟨setPlan_lines.trans (append_lines (continued_fits hs hl).1.1 hq), Nat.le_refl _⟩
    · cases h
  | done run outcome =>
    simp only [give, Option.map_eq_some_iff] at h
    obtain ⟨l, hl, rfl⟩ := h
    have hp := (ending_fits hs hl).1.1
    split
    · exact ⟨setPlan_lines.trans (append_lines hp hq), Nat.le_refl _⟩
    · exact ⟨append_lines hp hq, Nat.le_refl _⟩

end Profiles

open Profiles in
/-- After any commands, each given in any profile or with none set, every line is where its plan's
profile keeps it; one more command changes what ranks a skill only in the profile it works in; and
with none set, a command that names a planned run does what it does in the profile that planned it. -/
theorem R11 (known : List Profile) (inProject : Bool)
    (typed : List (Option Profile × Command)) :
    RecordedWherePlanned (afterAll known inProject typed) ∧
    (∀ (one : Option Profile × Command) (q : Profile) (skill : String),
      worksIn known (afterAll known inProject typed) one ≠ some q →
      uses (after known (afterAll known inProject typed) one) q skill =
        uses (afterAll known inProject typed) q skill) ∧
    ∀ (c : Command) (run : Nat) (plan : Plan),
      c.run = some run → (afterAll known inProject typed).plans run = some plan →
      after known (afterAll known inProject typed) (none, c) =
        after known (afterAll known inProject typed) (some plan.profile, c) := by
  have hs := afterAll_sound known inProject typed
  refine ⟨hs.recorded, fun one q skill hq => ?_, fun c run plan hc hp => ?_⟩
  rotate_left
  · simp only [after, worksIn, hc, found, hp]
  unfold after
  cases h : (worksIn known (afterAll known inProject typed) one).bind
      (give (afterAll known inProject typed) · one.2) with
  | none => rfl
  | some s' =>
    obtain ⟨p, hp, hg⟩ := Option.bind_eq_some_iff.mp h
    obtain ⟨hl, hn⟩ := give_lines hs (fun e => hq (by rw [hp, e])) hg
    exact lines_eq_uses hl hs hn skill
