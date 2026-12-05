import Emit
import Workspace
import Publication
import Lean
open AcJournal Lean

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/journal/generated.rs", rustSource),
  ("crates/ac-cli/src/workspace/generated.rs", AcWorkspace.rustSource),
  ("crates/ac-cli/src/workspace/wiki/generated.rs", AcPublication.rustSource),
  ("crates/ac-cli/src/journal/spec/PublicationRules.tla", AcPublication.tlaSource),
  ("crates/ac-cli/src/journal/spec/JournalRules.tla", tlaSource)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] =>
    for (path, content) in artifacts do IO.FS.writeFile path content
    return 0
  | ["check-generated"] =>
    for (path, content) in artifacts do
      if (← IO.FS.readFile path) != content then
        (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run make generate."
        return 1
    return 0
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | ["publication-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let current ← item.getObjValAs? Bool "current"
      let previous ← item.getObjValAs? Bool "previous"
      let name ← item.getObjValAs? String "file"
      let some file := AcPublication.files.find? (fun f => f.name == name) | throw "unknown file observation"
      return toJson (AcPublication.decide current previous file).name)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["workspace-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let name ← item.getObjValAs? String "action"
      let some action := AcWorkspace.actions.find? (fun a => a.name == name) | throw "unknown action"
      let facts ← AcWorkspace.guards.mapM fun g => do return (g, ← item.getObjValAs? Bool g.name)
      return toJson (AcWorkspace.allowed action (fun g => (facts.lookup g).getD false)))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let phaseName ← item.getObjValAs? String "phase"
      let actionName ← item.getObjValAs? String "action"
      let some phase := phases.find? (fun p => p.name.toLower == phaseName) | throw "unknown phase"
      let some action := actions.find? (fun a => a.name.toLower == actionName) | throw "unknown action"
      let revision ← item.getObjValAs? Nat "revision"
      let generation ← item.getObjValAs? Nat "generation"
      let expectedRevision ← item.getObjValAs? Nat "expected_revision"
      let expectedGeneration ← item.getObjValAs? Nat "expected_generation"
      let facts ← guards.mapM fun g => do return (g, ← item.getObjValAs? Bool g.name)
      let result := step ⟨phase, revision, generation⟩
        ⟨action, expectedRevision, expectedGeneration, fun g => (facts.lookup g).getD false⟩
      return match result with
      | none => Json.null
      | some s => Json.mkObj [("phase", toJson s.phase.name.toLower),
          ("revision", toJson s.revision), ("generation", toJson s.generation)])
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: journalspec generate | check-generated | rules | eval"
    return 2
