import Emit

open Lean AcDocs

def generatedPath := "crates/ac-cli/src/docs/generated.rs"

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] =>
    IO.FS.writeFile generatedPath generatedSource
    return 0
  | ["check-generated"] =>
    let actual ← IO.FS.readFile generatedPath
    if actual == generatedSource then return 0
    (← IO.getStderr).putStrLn s!"{generatedPath}: must match its specification. Run make generate and review the diff. See docs/Development.md#commands."
    return 1
  | ["rules"] =>
    (← IO.getStdout).putStr formatDocument
    return 0
  | ["ir"] =>
    (← IO.getStdout).putStr ir
    return 0
  | ["eval", name] =>
    let some profile := checkedProfiles.find? (fun profile => profile.name == name)
      | throw (IO.userError "unknown document profile")
    let input ← (← IO.getStdin).readToEnd
    let parsed ← IO.ofExcept (Json.parse input)
    let docs ← IO.ofExcept parsed.getArr?
    let results := docs.map fun doc =>
      let metadata := if (doc.getObjValAs? Bool "present").toOption == some true then
        some (doc.getObjValD "value") else none
      toJson ((profile.failures metadata).map Rule.json)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["eval-relations"] =>
    let input ← (← IO.getStdin).readToEnd
    let parsed ← IO.ofExcept (Json.parse input)
    let graphs ← IO.ofExcept (fromJson? parsed : Except String (List (List Relations.Edge)))
    (← IO.getStdout).putStrLn (toJson (graphs.map Relations.inferred)).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: docspec generate | check-generated | rules | ir | eval metadata|adr|files | eval-relations"
    return 2
