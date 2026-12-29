import Rules.R12

/-! Answers proofs/cases/R12.txt from the definitions the proof is about.
A case is the store, then commands with their words after colons. The answer is `+` or `-` for each
command, for accepted or refused; the run's newest line in each file that has one; the pages named
in the run's own file; and the pages named anywhere else, which the rule says is none. -/
open PageText

def word : String → Option Word
  | "hit" => some .hit | "miss" => some .miss | _ => none

def command (words : List String) : Option Command :=
  match words with
  | ["find", page] => some (.find page)
  | ["end", w, page] => (word w).map (.finish · page)
  | ["read", page] | ["search", page] | ["route", page] => some (.read page)
  | ["load", page] => some (.load "pack/review" page)
  | ["done", w, note] => some (.done (word w) note)
  | ["sync"] => some .sync
  | _ => none

def pages := ["maple", "river", "stone"]

def PageText.Word.name : Word → String
  | .hit => "hit" | .miss => "miss"

def told (l : Line) : String :=
  let skill := if l.skills.isEmpty then "-" else ",".intercalate l.skills
  let name (w : Option Word) := (w.map (·.name)).getD "-"
  s!"{l.need}|{skill}|{l.tools}|{l.outcome}|{name l.lookup}|{name l.wiki}|{l.note.getD "-"}"

def listed (l : List String) : String := if l.isEmpty then "-" else "+".intercalate l

def answer (case : String) : Option String := do
  let store :: rest := case.splitOn " " | none
  let store ← match store with
    | "machine" => some Store.machine | "sync" => some .sync | "project" => some .project
    | _ => none
  let commands ← rest.mapM fun c => command (c.splitOn ":")
  let mut s : State := { store }
  let mut taken := ""
  for c in commands do
    match give s c with
    | some next => s := next; taken := taken ++ "+"
    | none => taken := taken ++ "-"
  let mut outside := ""
  for (name, place) in [("journal", Place.journal), ("project", .project), ("remote", .remote)] do
    if let some l := s.files place then outside := outside ++ s!" {name}={told l}"
  let reached := pages.filter fun p => (outside.splitOn p).length > 1
  return s!"{taken}{outside} kept={listed s.kept.eraseDups} outside={listed reached}"

def main : IO UInt32 := do
  for case in (← (← IO.getStdin).readToEnd).splitOn "\n" do
    if case.isEmpty then continue
    let some said := answer case | IO.eprintln s!"not a case: {case}"; return 1
    IO.println said
  return 0
