import Emit

open Lean AcDocs

def generatedPath := "crates/ac-cli/src/docs/generated.rs"

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] =>
    IO.FS.writeFile generatedPath rustSource
    return 0
  | ["check-generated"] =>
    let actual ← IO.FS.readFile generatedPath
    if actual == rustSource then return 0
    (← IO.getStderr).putStrLn s!"{generatedPath}: must match its specification. Run make generate and review the diff. See docs/Development.md#commands."
    return 1
  | ["rules"] =>
    (← IO.getStdout).putStr formatDocument
    return 0
  | ["ir"] =>
    (← IO.getStdout).putStr ir
    return 0
  | ["eval"] =>
    let input ← (← IO.getStdin).readToEnd
    let parsed ← IO.ofExcept (Json.parse input)
    let docs ← IO.ofExcept parsed.getArr?
    let results := docs.map fun doc => toJson ((failures rules doc).map Rule.json)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: docspec generate | check-generated | rules | ir | eval"
    return 2
