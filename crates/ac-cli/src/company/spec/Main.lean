import Contract
import Lean
open AcCompany Lean

def main (args : List String) : IO UInt32 := do
  let path := "crates/ac-cli/src/company/generated.rs"
  match args with
  | ["generate"] => IO.FS.writeFile path rustSource; return 0
  | ["check-generated"] =>
    if (← IO.FS.readFile path) == rustSource then return 0
    (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run make generate."
    return 1
  | ["eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let selected ← item.getObjValAs? (List String) "selected"
      let source ← item.getObjValAs? String "source"
      let target ← item.getObjValAs? String "target"
      return toJson (visible selected ⟨source, target, ""⟩))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: companyspec generate | check-generated | eval"
    return 2
