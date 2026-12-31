import Rules.R17

/-! Answers proofs/cases/R17.txt from the definitions the proof is about.
A case is the store, then commands with their words after colons; one of three words stands for
all that Jira says of a ticket. The answer is `+` or `-` for each command, for one that worked or
not; the run's newest line in each file that has one; the lines the ticket step keeps; and each of
the three words that is in any file, which the rule says is none. -/
open TicketText

def said := ["maple", "river", "stone"]

def found (word : String) : Option Found :=
  match word.splitOn "=" with
  | [key, words] => some { key, words }
  | _ => none

def command (words : List String) : Option Command :=
  match words with
  | ["read", key, words] => some (.read key words)
  | ["fail", key, words] => some (.fail key words)
  | ["sprint", "-"] => some (.sprint [])
  | ["sprint", list] => ((list.splitOn ",").mapM found).map .sprint
  | ["finish"] => some (.finish none)
  | ["finish", words] => some (.finish (some words))
  | ["load"] => some (.load "pack/review")
  | ["done", note] => some (.done note)
  | ["sync"] => some .sync
  | _ => none

def told (l : Line) : String :=
  let skill := if l.skills.isEmpty then "-" else ",".intercalate l.skills
  s!"{l.need}|{skill}|{l.tools}|{l.outcome}|{l.note.getD "-"}"

def works : Command → Bool
  | .fail .. => false
  | _ => true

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
    | some next => s := next; taken := taken ++ (if works c then "+" else "-")
    | none => taken := taken ++ "-"
  let mut files := ""
  for (name, place) in [("journal", Place.journal), ("project", .project), ("remote", .remote)] do
    if let some l := s.files place then files := files ++ s!" {name}={told l}"
  let kept := if s.kept.isEmpty then "-" else " + ".intercalate s.kept
  let reached := said.filter fun p => ((files ++ kept).splitOn p).length > 1
  let reached := if reached.isEmpty then "-" else "+".intercalate reached
  return s!"{taken}{files} kept={kept} reached={reached}"

def main : IO UInt32 := do
  for case in (← (← IO.getStdin).readToEnd).splitOn "\n" do
    if case.isEmpty then continue
    let some said := answer case | IO.eprintln s!"not a case: {case}"; return 1
    IO.println said
  return 0
