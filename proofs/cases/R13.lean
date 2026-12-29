import Rules.R13
open R13

/-- Reads a page such as "2:open^1": its number, what the wiki answers for it and the pages it
names above it. A "-" before the answer means the space's list leaves the page out. "secret" is an
open page the scanner finds something in. -/
def page (text : String) : Option (Page × Bool) := do
  let [id, rest] := text.splitOn ":" | none
  let id ← id.toNat?
  let (listed, rest) := if rest.startsWith "-" then (false, (rest.drop 1).toString) else (true, rest)
  let (word, above) ← match rest.splitOn "^" with
    | [word] => some (word, [])
    | [word, up] => (up.splitOn ",").mapM String.toNat? |>.map (word, ·)
    | _ => none
  let answer ← match word with
    | "open" | "secret" => some (.shown .everyone (some above))
    | "named" => some (.shown .named (some above))
    | "notsaid" => some (.shown .notSaid (some above))
    | "abovenotsaid" => some (.shown .everyone none)
    | "maynotview" => some .mayNotView
    | "nothing" => some .nothing
    | _ => none
  return (⟨id, listed, answer⟩, word == "secret")

/-- The numbers of the pages that are copied. What follows "=>" is the answer the repository
keeps for the tests that run without Lean; it is not read here. -/
def answer (line : String) : String :=
  match (((line.splitOn " =>").headD "").splitOn " ").mapM page with
  | none => "unreadable case"
  | some pages =>
    let secrets := pages.filterMap fun (p, secret) => if secret then some p.id else none
    match copied (pages.map (·.1)) (fun _ id => secrets.contains id) with
    | [] => "none"
    | ids => ",".intercalate (ids.map toString)

def main : IO Unit := do
  let input ← IO.getStdin
  repeat
    let line ← input.getLine
    if line.isEmpty then break
    IO.println (answer line.trimAscii.toString)
