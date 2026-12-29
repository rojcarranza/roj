/-!
R14: Every skill is in exactly one state, and every state has a way out.

The definitions follow the tech spec, chapter 3 (the facts, what each state means, the way out).
Covers `state.rs`, `skill.rs` and `store.rs` in `crates/roj-core/src/`.

A way out counts only when it works: following it, again from each state it leads to, has to end
with the skill `current` or `edited`, or gone because no line in roj.toml asks for it.
-/

inductive State where
  | current | edited | behind | editedBehind | drifted | conflicted | missing | unmanaged
  deriving DecidableEq, Repr

/-- The source's lines in roj.toml. -/
structure Line where
  repo : Nat
  ref : Option Nat
  deriving DecidableEq

/-- The skill's line in roj.lock. Its ref is optional: what the source followed when locked. -/
structure Locked where
  repo : Nat
  ref : Option Nat
  commit : Nat
  deriving DecidableEq

/-- The working copy: the commit it was written from, when that is recorded, and whether it
differs from the stored copy of that commit. -/
structure Copy where
  writtenFrom : Option Nat
  edited : Bool
  deriving DecidableEq

structure Facts where
  line : Option Line
  locked : Option Locked
  copy : Option Copy
  conflict : Bool
  deriving DecidableEq

def Facts.gone : Facts := ⟨none, none, none, false⟩

/-- Some file still names the skill. -/
def Facts.known (f : Facts) : Prop :=
  f.line.isSome ∨ f.locked.isSome ∨ f.copy.isSome

def differs (m : Line) (l : Locked) : Prop :=
  m.repo ≠ l.repo ∨ ∃ a b, m.ref = some a ∧ l.ref = some b ∧ a ≠ b

/-- What each state means. -/
def Means (f : Facts) : State → Prop
  | .missing => (f.copy = none ∧ (f.line.isSome ∨ f.locked.isSome)) ∨
      (f.copy.isSome ∧ f.line.isSome ∧ f.locked = none)
  | .unmanaged => f.copy.isSome ∧ f.line = none
  | .conflicted => f.copy.isSome ∧ f.line.isSome ∧ f.locked.isSome ∧ f.conflict = true
  | .drifted => f.copy.isSome ∧ f.conflict = false ∧
      ∃ m l, f.line = some m ∧ f.locked = some l ∧ differs m l
  | .current => agrees true false
  | .edited => agrees true true
  | .behind => agrees false false
  | .editedBehind => agrees false true
where
  /-- The lines agree; `same`: the copy was written from the locked commit. -/
  agrees (same edited : Bool) : Prop :=
    f.conflict = false ∧ ∃ m l c, f.line = some m ∧ f.locked = some l ∧ f.copy = some c ∧
      ¬ differs m l ∧ (c.writtenFrom = some l.commit ↔ same = true) ∧ c.edited = edited

def refsDiffer : Option Nat → Option Nat → Bool
  | some a, some b => a != b
  | _, _ => false

/-- The one function that works the state out. -/
def stateOf (f : Facts) : Option State :=
  match f.copy, f.line, f.locked with
  | none, none, none => none
  | none, _, _ => some .missing
  | some _, none, _ => some .unmanaged
  | some _, some _, none => some .missing
  | some c, some m, some l =>
    if f.conflict then some .conflicted
    else if m.repo != l.repo || refsDiffer m.ref l.ref then some .drifted
    else if c.writtenFrom = some l.commit then some (if c.edited then .edited else .current)
    else some (if c.edited then .editedBehind else .behind)

/-- The commands the ways out name. `resolve` is `roj update <skill> --resolve mine` or `theirs`. -/
inductive Command where
  | doctorFix | update | resolve | adopt
  deriving DecidableEq

/-- What a command finds outside the skill's own files. -/
structure World where
  /-- The newest commit upstream. -/
  upstream : Nat
  /-- The source `--adopt` is given. -/
  source : Line
  /-- The commit of the stored copy nearest to an adopted folder. -/
  nearest : Nat
  /-- An edit is still a difference after it was merged with upstream. -/
  editStays : Bool

/-- `update` on an edit that clashes with upstream writes nothing and names `--resolve`, so
here it stands for both. It is refused for a skill no line asks for. -/
def updated (w : World) (f : Facts) : Facts :=
  match f.line with
  | none => f
  | some m =>
    ⟨some m, some ⟨m.repo, m.ref, w.upstream⟩,
      some ⟨some w.upstream, f.copy.any (·.edited) && w.editStays⟩, false⟩

def run (w : World) (f : Facts) : Command → Facts
  | .doctorFix =>
    if f.line = none then .gone
    else match stateOf f, f.locked with
      | some .missing, some l | some .behind, some l =>
        { f with copy := some ⟨some l.commit, false⟩ }
      | _, _ => f
  | .update | .resolve => updated w f
  | .adopt =>
    -- A lock line that is still there keeps its commit.
    match stateOf f, f.copy with
    | some .unmanaged, some c =>
      ⟨some w.source,
        some ⟨w.source.repo, w.source.ref, (f.locked.map (·.commit)).getD w.upstream⟩,
        some ⟨some w.nearest, c.edited⟩, false⟩
    | _, _ => f

/-- The way out `roj doctor` names for each state; none is needed from the first two. -/
def wayOut (f : Facts) : State → List Command
  | .current | .edited => []
  | .behind => [.doctorFix]
  | .editedBehind | .drifted => [.update]
  | .conflicted => [.resolve]
  -- `doctor --fix` refetches the locked version, so it needs a line in roj.lock.
  | .missing => if f.locked.isSome then [.doctorFix] else [.update]
  | .unmanaged => [.adopt, .doctorFix]

/-- One step: the first command named that changes anything. `backwards` tries the last first. -/
def step (w : World) (backwards : Bool) (f : Facts) : Facts :=
  let named := ((stateOf f).map (wayOut f)).getD []
  let tried := if backwards then named.reverse else named
  ((tried.map (run w f)).find? (· ≠ f)).getD f

def steps (w : World) (backwards : Bool) : Nat → Facts → Facts
  | 0, f => f
  | n + 1, f => steps w backwards n (step w backwards f)

def Settled (f : Facts) : Prop :=
  f = .gone ∨ stateOf f = some .current ∨ stateOf f = some .edited

theorem refsDiffer_iff (x y : Option Nat) :
    refsDiffer x y = true ↔ ∃ a b, x = some a ∧ y = some b ∧ a ≠ b := by
  cases x <;> cases y <;> simp [refsDiffer]

/-- The function says a state exactly when the state's meaning holds. -/
theorem stateOf_means (f : Facts) (s : State) : stateOf f = some s ↔ Means f s := by
  obtain ⟨line, locked, copy, conflict⟩ := f
  rcases copy with _ | ⟨from_, edited⟩ <;> rcases line with _ | m <;> rcases locked with _ | l
  case some.some.some =>
    have drift : (m.repo != l.repo || refsDiffer m.ref l.ref) = true ↔ differs m l := by
      simp [differs, refsDiffer_iff]
    by_cases d : differs m l <;> by_cases same : from_ = some l.commit <;>
      cases conflict <;> cases edited <;> cases s <;>
      simp_all [stateOf, Means, Means.agrees]
  all_goals cases s <;> simp [stateOf, Means, Means.agrees]

theorem refsDiffer_self (x : Option Nat) : refsDiffer x x = false := by
  cases x <;> simp [refsDiffer]

theorem step_rest (w : World) (b : Bool) (f : Facts) (h : Settled f) : step w b f = f := by
  rcases h with h | h | h
  · subst h; cases b <;> simp [step, stateOf, Facts.gone]
  · cases b <;> simp [step, h, wayOut]
  · cases b <;> simp [step, h, wayOut]

theorem updated_settled (w : World) (f : Facts) (m : Line) (h : f.line = some m) :
    Settled (updated w f) := by
  cases e : (f.copy.any (·.edited) && w.editStays) <;>
    simp [Settled, updated, h, stateOf, refsDiffer_self, e]

theorem known_stateOf (f : Facts) (known : f.known) : ∃ s, stateOf f = some s := by
  obtain ⟨line, locked, copy, conflict⟩ := f
  rcases copy with _ | c <;> rcases line with _ | m <;> rcases locked with _ | l <;>
    simp_all [Facts.known, stateOf]
  split
  · exact ⟨_, rfl⟩
  · split
    · exact ⟨_, rfl⟩
    · split <;> exact ⟨_, rfl⟩

theorem updated_changes (w : World) (f : Facts) (m : Line) (h : f.line = some m)
    (open_ : ¬ Settled f) : updated w f ≠ f :=
  fun same => open_ (same ▸ updated_settled w f m h)

/-- One command settles a skill that has both lines and a working copy. -/
theorem full_step (w : World) (b : Bool) (m : Line) (l : Locked) (c : Copy) (k : Bool) :
    Settled (step w b ⟨some m, some l, some c, k⟩) := by
  by_cases rest : Settled ⟨some m, some l, some c, k⟩
  · rw [step_rest w b _ rest]; exact rest
  have changes := updated_changes w _ m rfl rest
  have settled := updated_settled w ⟨some m, some l, some c, k⟩ m rfl
  obtain ⟨s, h⟩ := known_stateOf ⟨some m, some l, some c, k⟩ (by simp [Facts.known])
  cases s
  case current => exact absurd (.inr (.inl h)) rest
  case edited => exact absurd (.inr (.inr h)) rest
  case behind =>
    have same : ⟨some l.commit, false⟩ ≠ c := by
      rintro rfl
      exact rest (by simp_all [stateOf]; grind)
    have after : Settled ⟨some m, some l, some ⟨some l.commit, false⟩, k⟩ := by
      right; left
      simp [stateOf] at h ⊢
      grind
    cases b <;> simp_all [step, wayOut, run]
  case missing => exact absurd ((stateOf_means _ _).mp h) (by simp [Means])
  case unmanaged => exact absurd ((stateOf_means _ _).mp h) (by simp [Means])
  all_goals cases b <;> simp_all [step, wayOut, run]

theorem settles (w : World) (b : Bool) (f : Facts) (known : f.known) :
    Settled (steps w b 2 f) := by
  have rests (g : Facts) (h : Settled g) : Settled (step w b g) := by
    rw [step_rest w b g h]; exact h
  obtain ⟨line, locked, copy, k⟩ := f
  show Settled (step w b (step w b _))
  rcases copy with _ | c <;> rcases line with _ | m <;> rcases locked with _ | l
  case some.some.some => exact rests _ (full_step ..)
  case none.some.some =>
    have : step w b ⟨some m, some l, none, k⟩ =
        ⟨some m, some l, some ⟨some l.commit, false⟩, k⟩ := by
      cases b <;> simp [step, stateOf, wayOut, run]
    rw [this]; exact full_step ..
  case none.none.none =>
    simp [Facts.known] at known
  case none.none.some =>
    apply rests; left; cases b <;> simp [step, stateOf, wayOut, run, Facts.gone]
  case none.some.none =>
    have h := updated_settled w ⟨some m, none, none, k⟩ m rfl
    have : step w b ⟨some m, none, none, k⟩ = updated w ⟨some m, none, none, k⟩ := by
      cases b <;> simp [step, stateOf, wayOut, run, updated]
    rw [this]; exact rests _ h
  case some.some.none =>
    have h := updated_settled w ⟨some m, none, some c, k⟩ m rfl
    have : step w b ⟨some m, none, some c, k⟩ = updated w ⟨some m, none, some c, k⟩ := by
      cases b <;> simp [step, stateOf, wayOut, run, updated]
    rw [this]; exact rests _ h
  all_goals
    cases b
    · simp only [step, stateOf]
      exact full_step ..
    · apply rests; left; simp [step, stateOf, wayOut, run, Facts.gone]

/-- Every skill is in exactly one state. From any state, in whichever order the commands named
are tried, following the ways out settles the skill within two commands. -/
theorem R14 (f : Facts) (known : f.known) :
    (∃ s, Means f s ∧ ∀ t, Means f t → t = s) ∧
      ∀ (w : World) (backwards : Bool), Settled (steps w backwards 2 f) := by
  constructor
  · obtain ⟨s, h⟩ := known_stateOf f known
    refine ⟨s, (stateOf_means f s).mp h, fun t ht => ?_⟩
    have := (stateOf_means f t).mpr ht
    simp_all
  · intro w backwards
    exact settles w backwards f known
