import Emit

open Lean AcDocs

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/docs/generated.rs", rustSource),
  ("docs/document-rules.json", ir),
  ("docs/document-format.md", formatDocument)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] =>
    for (path, content) in artifacts do
      IO.FS.writeFile path content
    return 0
  | ["check-generated"] =>
    let mut failed := false
    for (path, content) in artifacts do
      let actual ← IO.FS.readFile path
      if actual != content then
        (← IO.getStderr).putStrLn s!"{path}: 명세에서 다시 생성해야 한다."
        failed := true
    return if failed then 1 else 0
  | ["eval"] =>
    let input ← (← IO.getStdin).readToEnd
    let parsed ← IO.ofExcept (Json.parse input)
    let docs ← IO.ofExcept parsed.getArr?
    let results := docs.map fun doc => toJson ((failures rules doc).map Rule.json)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: docspec generate | check-generated | eval"
    return 2
