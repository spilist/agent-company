import Emit

open Lean AcIssues

def main (args : List String) : IO UInt32 := do
  let outputs := [("crates/ac-cli/src/issues/generated.rs", rustSource),
    (".github/ISSUE_TEMPLATE/Design.md", designTemplate)]
  match args with
  | ["generate"] =>
    for (path, value) in outputs do IO.FS.writeFile path value
    return 0
  | ["check-generated"] =>
    for (path, value) in outputs do
      if (← IO.FS.readFile path) != value then
        (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run make generate and review the diff."
        return 1
    return 0
  | ["eval"] =>
    let input ← (← IO.getStdin).readToEnd
    let value ← IO.ofExcept (Json.parse input)
    let facts : Array Facts ← IO.ofExcept (fromJson? value)
    (← IO.getStdout).putStrLn (toJson (facts.map fun fact => [admits fact, admitsNote false false fact, admitsNote false true fact,
      admitsNote true false fact, admitsNote true true fact])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: issuespec generate | check-generated | eval"
    return 2
