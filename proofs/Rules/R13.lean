/-!
R13: A page with a read restriction, its own or from a page above, is never copied from a
Confluence space, and neither is a page in which a secret is found.

The definitions follow ADR-0049: a page is copied only when the wiki said that nobody is named in
its read restriction and said so of everything above it, "the wiki did not say" counts as
restricted, and a page the scanner finds a secret in is left out before the copy is scanned again.
They are about what the wiki answers; whether its answers are true is outside them.
-/

namespace R13

/-- What a page says of who may read it. -/
inductive Reading where
  | everyone
  | named
  | notSaid
  deriving DecidableEq

/-- What the wiki answers for the number of a page or a folder. -/
inductive Answer where
  /-- It shows the page, with the pages it names above it, if it names them. -/
  | shown (reading : Reading) (above : Option (List Nat))
  /-- The person is signed in and may not view it. -/
  | mayNotView
  | nothing

structure Page where
  id : Nat
  /-- Whether the space's list names it. Only such a page can be copied. -/
  listed : Bool
  answer : Answer

abbrev Wiki := List Page

def Wiki.answer (w : Wiki) (id : Nat) : Answer :=
  match w.find? (·.id == id) with
  | some p => p.answer
  | none => .nothing

/-- A read restriction, the page's own or from a page above it, however far up. -/
inductive Restricted (w : Wiki) : Nat → Prop where
  | own {id above} : w.answer id = .shown .named above → Restricted w id
  | mayNotView {id} : w.answer id = .mayNotView → Restricted w id
  | notSaid {id above} : w.answer id = .shown .notSaid above → Restricted w id
  | nothing {id} : w.answer id = .nothing → Restricted w id
  | aboveNotSaid {id reading} : w.answer id = .shown reading none → Restricted w id
  | fromAbove {id reading above up} :
      w.answer id = .shown reading (some above) → up ∈ above → Restricted w up → Restricted w id

def step (keep : List Nat → Nat → Bool) (ids : List Nat) : List Nat := ids.filter (keep ids)

/-- Drops the pages `keep` refuses, and asks again about those that are left, until it refuses none. -/
def settle (keep : List Nat → Nat → Bool) (ids : List Nat) : List Nat :=
  if (step keep ids).length < ids.length then settle keep (step keep ids) else ids
termination_by ids.length
decreasing_by assumption

/-- Whether the page itself is open and everything the wiki names above it is still in. -/
def mayStay (w : Wiki) (ids : List Nat) (id : Nat) : Bool :=
  match w.answer id with
  | .shown .everyone (some above) => above.all ids.contains
  | _ => false

/-- The scanner's findings may differ from round to round, since each round writes the lists of
the copy again: it says, for the pages in the copy, which of them hold a secret. -/
abbrev Scan := List Nat → Nat → Bool

def clean (scan : Scan) (ids : List Nat) (id : Nat) : Bool := !scan ids id

/-- A secret is found in the page, in the first scan or a later one. -/
inductive SecretFound (scan : Scan) : List Nat → Nat → Prop where
  | now {ids id} : scan ids id = true → SecretFound scan ids id
  | later {ids id} : SecretFound scan (step (clean scan) ids) id → SecretFound scan ids id

/-- The listed pages nothing restricts, before any scan. -/
def readable (w : Wiki) : List Nat :=
  let isOpen := settle (mayStay w) (w.map (·.id))
  (w.filter (fun p => p.listed && isOpen.contains p.id)).map (·.id)

/-- The pages of the finished copy. -/
def copied (w : Wiki) (scan : Scan) : List Nat :=
  settle (clean scan) (readable w)

theorem kept_all {p : Nat → Bool} {ids : List Nat} (h : ¬(ids.filter p).length < ids.length) :
    ∀ id ∈ ids, p id = true := by
  have := List.length_filter_le p ids
  exact List.length_filter_eq_length_iff.mp (by omega)

theorem settled (keep : List Nat → Nat → Bool) (ids : List Nat) :
    ∀ id ∈ settle keep ids, keep (settle keep ids) id = true := by
  fun_induction settle keep ids with
  | case1 _ _ ih => exact ih
  | case2 ids h => exact kept_all h

theorem settle_sub (keep : List Nat → Nat → Bool) (ids : List Nat) :
    ∀ id ∈ settle keep ids, id ∈ ids := by
  fun_induction settle keep ids with
  | case1 _ _ ih => exact fun id h => (List.mem_filter.mp (ih id h)).1
  | case2 => exact fun _ h => h

theorem settle_step (keep : List Nat → Nat → Bool) (ids : List Nat) :
    settle keep ids = settle keep (step keep ids) := by
  by_cases h : (step keep ids).length < ids.length
  · conv => lhs; unfold settle
    simp only [h, ite_true]
  · rw [step, List.filter_eq_self.mpr (kept_all h)]

theorem restricted_not_open {w : Wiki} {ids : List Nat} {id : Nat} (h : Restricted w id) :
    id ∉ settle (mayStay w) ids := by
  induction h with
  | fromAbove answer upMem _ ih =>
    intro inside
    have stay := settled _ _ _ inside
    unfold mayStay at stay
    rw [answer] at stay
    split at stay
    · next eq =>
      cases eq
      exact ih (List.contains_iff_mem.mp (List.all_eq_true.mp stay _ upMem))
    · cases stay
  | own a | mayNotView a | notSaid a | nothing a | aboveNotSaid a =>
    intro inside
    have stay := settled _ _ _ inside
    unfold mayStay at stay
    rw [a] at stay
    split at stay <;> simp_all

theorem found_not_copied {scan : Scan} {ids : List Nat} {id : Nat}
    (h : SecretFound scan ids id) : id ∉ settle (clean scan) ids := by
  induction h with
  | now found =>
    rw [settle_step]
    intro inside
    have := (List.mem_filter.mp (settle_sub _ _ _ inside)).2
    simp [clean, found] at this
  | later _ ih =>
    rw [settle_step]
    exact ih

end R13

open R13 in
theorem R13 (w : Wiki) (scan : Scan) (id : Nat) (inCopy : id ∈ copied w scan) :
    ¬Restricted w id ∧ ¬SecretFound scan (readable w) id := by
  refine ⟨fun restricted => ?_, fun found => found_not_copied found inCopy⟩
  have listed := settle_sub _ _ _ inCopy
  simp only [readable, List.mem_map, List.mem_filter, Bool.and_eq_true] at listed
  obtain ⟨p, ⟨_, _, isOpen⟩, rfl⟩ := listed
  exact restricted_not_open restricted (by simpa using isOpen)

namespace R13

theorem settle_keeps (w : Wiki) (good : Nat → Prop)
    (closed : ∀ id, good id →
      ∃ above, w.answer id = .shown .everyone (some above) ∧ ∀ up ∈ above, good up)
    (ids : List Nat) (all : ∀ id, good id → id ∈ ids) :
    ∀ id, good id → id ∈ settle (mayStay w) ids := by
  fun_induction settle (mayStay w) ids with
  | case1 ids _ ih =>
    refine ih fun id g => List.mem_filter.mpr ⟨all id g, ?_⟩
    obtain ⟨above, answer, up⟩ := closed id g
    simp only [mayStay, answer, List.all_eq_true]
    exact fun u m => by simpa using all u (up u m)
  | case2 => exact all

/-- The rule does not hold by copying nothing: every listed page that nothing restricts is
readable, and is copied when no scan finds anything. -/
theorem copies_the_rest (w : Wiki) (p : Page) (mem : p ∈ w) (listed : p.listed = true)
    (free : ¬Restricted w p.id) : p.id ∈ copied w (fun _ _ => false) := by
  have isOpen : p.id ∈ settle (mayStay w) (w.map (·.id)) := by
    refine settle_keeps w (fun id => ¬Restricted w id) ?_ _ ?_ p.id free
    · intro id g
      match a : w.answer id with
      | .shown .everyone (some above) =>
        exact ⟨above, rfl, fun up m r => g (.fromAbove a m r)⟩
      | .shown .everyone none => exact absurd (.aboveNotSaid a) g
      | .shown .named _ => exact absurd (.own a) g
      | .shown .notSaid _ => exact absurd (.notSaid a) g
      | .mayNotView => exact absurd (.mayNotView a) g
      | .nothing => exact absurd (.nothing a) g
    · intro id g
      apply Classical.byContradiction
      intro out
      refine g (.nothing ?_)
      unfold Wiki.answer
      have : w.find? (·.id == id) = none := by
        simp only [List.find?_eq_none, beq_iff_eq]
        exact fun q m e => out (List.mem_map.mpr ⟨q, m, e⟩)
      rw [this]
  have : p.id ∈ readable w := by
    simp only [readable, List.mem_map, List.mem_filter, Bool.and_eq_true]
    exact ⟨p, ⟨mem, listed, by simpa using isOpen⟩, rfl⟩
  have quiet : step (clean fun _ _ => false) (readable w) = readable w :=
    List.filter_eq_self.mpr fun _ _ => rfl
  unfold copied settle
  rw [quiet]
  simpa using this

end R13
