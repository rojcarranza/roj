import Rules.R16

/-! Answers proofs/cases/R16.txt from the definitions the proof is about.
A case has its parts between bars: the yeses the plan has, where its ticket step stands, the
command and that command's words. The answer is each argument the program is started with, or
`nothing`. -/
open JiraReads

def command : List String → Option Command
  | ["read", typed] => some (.read typed 0)
  | ["read", typed, comments] => comments.toNat?.map (.read typed)
  | ["sprint"] => some .sprint
  | "run" :: arguments => some (.run arguments)
  | ["check"] => some .check
  | _ => none

def answer (case : String) : Option String := do
  let yes :: state :: rest := case.splitOn "|" | none
  let (plan, step) ← match yes with
    | "none" => some (false, false) | "plan" => some (true, false)
    | "step" => some (false, true) | "both" => some (true, true) | _ => none
  let state ← match state with
    | "planned" => some StepState.planned | "running" => some .running
    | "done" | "skipped" => some .ended | _ => none
  match started { plan, step, state } (← command rest) with
  | some arguments => some ("".intercalate (arguments.map fun a => s!"[{a}]"))
  | none => some "nothing"

def main : IO UInt32 := do
  for case in (← (← IO.getStdin).readToEnd).splitOn "\n" do
    if case.isEmpty then continue
    let some said := answer case | IO.eprintln s!"not a case: {case}"; return 1
    IO.println said
  return 0
