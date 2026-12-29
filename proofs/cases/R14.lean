import Rules.R14

/-!
Reads "<line> <locked> <copy> <first>" from each line of R14.txt and prints the states the skill
goes through while its ways out are followed.

- line: `-`, or `repo:ref` in roj.toml.
- locked: `-`, or `repo:ref:commit` in roj.lock.
- copy: `-`, or `commit:unedited`, `commit:edited` or `commit:clash`, an edit of a line upstream
  changed too. `?` for the commit is a copy with no record of what it was written from.
- first: `first` or `last`, which of the commands a way out names is tried first.

Upstream's newest commit is 2, and repository 1 is the one an adopted folder is registered with.
A ref is `-`, 1 or 2.
-/

def number? (s : String) : Option Nat := s.toNat?

def readFacts (line locked copy : String) : Option Facts := do
  let line ← match line.splitOn ":" with
    | ["-"] => some none
    | [repo, ref] => some (some ⟨← repo.toNat?, number? ref⟩)
    | _ => none
  let locked ← match locked.splitOn ":" with
    | ["-"] => some none
    | [repo, ref, commit] => some (some ⟨← repo.toNat?, number? ref, ← commit.toNat?⟩)
    | _ => none
  let copy ← match copy.splitOn ":" with
    | ["-"] => some none
    | [commit, edited] => some (some ⟨number? commit, edited != "unedited"⟩)
    | _ => none
  some ⟨line, locked, copy, false⟩

/-- The states' names as `roj list` prints them. -/
def name (f : Facts) : String :=
  match stateOf f with
  | none => "gone"
  | some .current => "current"
  | some .edited => "edited"
  | some .behind => "behind"
  | some .editedBehind => "edited-behind"
  | some .drifted => "drifted"
  | some .conflicted => "conflicted"
  | some .missing => "missing"
  | some .unmanaged => "unmanaged"

def walk (w : World) (backwards : Bool) : Nat → Facts → List String
  | 0, f => [name f]
  | n + 1, f =>
    let next := step w backwards f
    if next = f then [name f] else name f :: walk w backwards n next

def answer (text : String) : String :=
  match text.trimAscii.toString.splitOn " " with
  | [line, locked, copy, first] =>
    match readFacts line locked copy with
    | none => "unreadable case"
    | some f =>
      -- `--adopt` compares texts. A copy with no record is one of commit 1 in the cases. A copy that
      -- clashes is as near to one commit as to the other, and then the registered one counts.
      let registered := (f.locked.map (·.commit)).getD 2
      let nearest := if copy.endsWith "clash" then registered
        else (f.copy.bind (·.writtenFrom)).getD 1
      " ".intercalate (walk ⟨2, ⟨1, none⟩, nearest, true⟩ (first == "last") 3 f)
  | _ => "unreadable case"

def main : IO Unit := do
  let input ← IO.getStdin
  repeat
    let line ← input.getLine
    if line.isEmpty then break
    IO.println (answer line)
