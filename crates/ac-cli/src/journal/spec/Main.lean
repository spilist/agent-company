import Emit
import Workspace
import Publication
import Delivery
import MachineFiles
import Provider
import InputVisibility
import SourceOrigin
import Board
import Lean
open AcJournal Lean

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/journal/generated.rs", rustSource),
  ("crates/ac-cli/src/workspace/source_inventory/generated.rs", AcSourceOrigin.rustSource),
  ("crates/ac-cli/src/workspace/generated.rs", AcWorkspace.rustSource),
  ("crates/ac-cli/src/workspace/provider/generated.rs", AcProvider.rustSource),
  ("crates/ac-cli/src/workspace/board/generated.rs", AcBoard.rustSource),
  ("web/src/input-status.generated.ts", AcInputVisibility.tsSource),
  ("crates/ac-cli/src/workspace/wiki/generated.rs", AcPublication.rustSource),
  ("crates/ac-cli/src/workspace/delivery/generated.rs", AcDelivery.rustSource),
  ("crates/ac-cli/src/workspace/files/generated.rs", AcMachineFiles.rustSource),
  ("crates/ac-cli/src/journal/spec/generated/DeliveryRules.tla", AcDelivery.tlaSource),
  ("crates/ac-cli/src/journal/spec/generated/PublicationRules.tla", AcPublication.tlaSource),
  ("crates/ac-cli/src/journal/spec/generated/JournalRules.tla", tlaSource)]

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
  | ["provider-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do return toJson (AcProvider.valid (← item.getStr?)))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["source-origin-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let human ← item.getObjValAs? Bool "human"
      let internal ← item.getObjValAs? Bool "internal"
      return Json.mkObj [("origin", toJson (AcSourceOrigin.classify human internal).name.toLower),
        ("permitted", toJson (AcSourceOrigin.permitsHumanSource human internal))])
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["statement-origin-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM AcSourceOrigin.evaluate)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("board", AcBoard.rules), ("workspace", AcWorkspace.rules),
      ("delivery", AcDelivery.rules), ("wiki", AcPublication.rules),
      ("files", AcMachineFiles.rules)])).compress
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
