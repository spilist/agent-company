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
  | ["files-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM AcMachineFiles.evaluate)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["delivery-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let pn ← item.getObjValAs? String "phase"
      let an ← item.getObjValAs? String "action"
      let some phase := AcDelivery.phases.find? (fun p => p.name.toLower == pn) | throw "unknown phase"
      let some action := AcDelivery.actions.find? (fun a => a.name.toLower == an) | throw "unknown action"
      let fs ← AcDelivery.guards.mapM fun g => do return (g, ← item.getObjValAs? Bool g.name)
      return match AcDelivery.step phase action (fun g => (fs.lookup g).getD false) with
        | none => Json.null
        | some p => toJson p.name.toLower)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["delivery-availability-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let name ← item.getStr?
      let some availability := AcDelivery.availabilities.find? (fun a => a.name.toLower == name)
        | throw "unknown availability"
      return toJson (AcDelivery.canStart availability))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["board-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM AcBoard.evaluate)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["workspace-fresh-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let age ← (← item.getObjVal? "age").getNat?
      let valid ← (← item.getObjVal? "valid").getNat?
      return toJson (AcWorkspace.fresh age valid))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["delivery-due-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let hold ← (← item.getObjVal? "hold").getNat?
      let age ← (← item.getObjVal? "age").getNat?
      let direct ← (← item.getObjVal? "direct").getBool?
      return toJson (AcDelivery.due hold age direct))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["delivery-blocks-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let pn ← item.getObjValAs? String "phase"
      let some phase := AcDelivery.phases.find? (fun p => p.name.toLower == pn) | throw "unknown phase"
      return toJson (AcDelivery.blocks phase (← item.getObjValAs? Bool "current")
        (← item.getObjValAs? Bool "received") (← item.getObjValAs? Bool "conflict")))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["delivery-shown-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let pn ← item.getObjValAs? String "phase"
      let some phase := AcDelivery.phases.find? (fun p => p.name.toLower == pn) | throw "unknown phase"
      let current ← item.getObjValAs? Bool "current"
      return Json.mkObj [("label", toJson (AcDelivery.shown phase current).label),
        ("note", toJson (AcDelivery.note phase current (← item.getObjValAs? Bool "received")).name.toLower)])
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["publication-reading-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let ready ← item.getObjValAs? Bool "ready"
      let current ← item.getObjValAs? Bool "current"
      let file ← match ← item.getObjValAs? (Option String) "file" with
        | some name => match AcPublication.files.find? (fun f => f.name == name) with
          | some f => pure (some f) | none => throw "unknown file observation"
        | none => pure none
      return Json.mkObj [
        ("reading", toJson (AcPublication.reading current file (← item.getObjValAs? Bool "covered")).label),
        ("proposal", toJson (AcPublication.proposalLabel current ready)),
        ("critique", toJson (AcPublication.critiqueLabel (← item.getObjValAs? (Option Nat) "required") ready))])
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["publication-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let current ← item.getObjValAs? Bool "current"
      let previous ← item.getObjValAs? Bool "previous"
      let covered ← item.getObjValAs? Bool "covered"
      let authorized ← item.getObjValAs? Bool "authorized"
      let reviewed ← item.getObjValAs? Bool "reviewed"
      let name ← item.getObjValAs? String "file"
      let some file := AcPublication.files.find? (fun f => f.name == name) | throw "unknown file observation"
      return toJson (AcPublication.decide current previous covered authorized reviewed file).name)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["commission-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      return toJson (AcWorkspace.commissioned (← item.getObjValAs? Bool "actor")
        (← item.getObjValAs? Bool "scope") (← item.getObjValAs? Bool "capability")
        (← item.getObjValAs? Bool "revoked") (← item.getObjValAs? Bool "generation")
        (← item.getObjValAs? Bool "enrolled")))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["grant-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      return toJson (AcWorkspace.granted (← item.getObjValAs? Bool "actor")
        (← item.getObjValAs? Bool "scope") (← item.getObjValAs? Bool "capability") (← item.getObjValAs? Bool "revoked")))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["review-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      return toJson (AcWorkspace.reviewEligible (← item.getObjValAs? Bool "subject")
        (← item.getObjValAs? Bool "independent") (← item.getObjValAs? Bool "complete")
        (← item.getObjValAs? Bool "available") (← item.getObjValAs? Bool "disposed") (← item.getObjValAs? Bool "blockers")))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["review-count-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      return toJson (AcWorkspace.reviewReady (← item.getObjValAs? Nat "required") (← item.getObjValAs? Nat "eligible") (← item.getObjValAs? Bool "blockers")))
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
