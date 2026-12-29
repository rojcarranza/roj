import Rules.R11

/-! Answers proofs/cases/R11.txt from the definitions the proof is about.
A case is `own` or `shared`, for who keeps the journal, then commands as `profile:command:run`.
The answer is `+` or `-` for each command, for accepted or refused; every run's newest line in every
journal file, as `file/profile/run=skill,tools,outcome,searched`; and what ranks the skill in each
profile, as `profile~runs/partly/dropped`. -/
open Profiles

def skill := "pack/review"

def command (words : List String) : Option (Profile × Command) :=
  match words with
  | [p, "plan"] => some (p, .plan)
  | [p, "open"] => some (p, .open skill)
  | [p, name, run] => do
    let run ← run.toNat?
    match name with
    | "load" => some (p, .load run skill)
    | "tool" => some (p, .tool run)
    | "search" => some (p, .search run)
    | "partial" => some (p, .done run .partly)
    | "dropped" => some (p, .done run .dropped)
    | _ => none
  | _ => none

def Profiles.Outcome.word : Outcome → String
  | .started => "started" | .partly => "partial" | .dropped => "dropped"

def told (file : String) (l : Line) : String :=
  let skill := if l.skills.isEmpty then "-" else ",".intercalate l.skills
  let searched := if l.searched then "hit" else "-"
  s!"{file}/{l.profile}/{l.run}={skill},{l.tools},{l.outcome.word},{searched}"

def profiles := ["personal", "work"]

def answer (case : String) : Option String := do
  let store :: rest := case.splitOn " " | none
  let commands ← rest.mapM fun c => command (c.splitOn ":")
  let mut s := empty (store == "shared")
  let mut taken := ""
  for (p, c) in commands do
    match give s p c with
    | some next => s := next; taken := taken ++ "+"
    | none => taken := taken ++ "-"
  let mut parts := [taken]
  for (name, file) in [("personal", File.own "personal"), ("work", .own "work"), ("shared", .shared)] do
    for p in profiles do
      for run in List.range s.next do
        let mine := (s.journal file).filter fun l => l.profile == p && l.run == run
        if let some l := mine.getLast? then parts := parts ++ [told name l]
  for p in profiles do
    let u := uses s p skill
    parts := parts ++ [s!"{p}~{u.runs}/{u.partly}/{u.dropped}"]
  return " ".intercalate parts

def main : IO UInt32 := do
  for case in (← (← IO.getStdin).readToEnd).splitOn "\n" do
    if case.isEmpty then continue
    let some said := answer case | IO.eprintln s!"not a case: {case}"; return 1
    IO.println said
  return 0
