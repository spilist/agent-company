import Contract
import Containers
import Lean

open AcConversations
open Lean

def evaluate (item : Json) : Except String Json := do
  match ← item.getObjValAs? String "check" with
  | "head" =>
    return toJson (classifyHead (← item.getObjValAs? Bool "selected")
      (← item.getObjValAs? Bool "expected")).rust
  | "range" =>
    return toJson (validRange (← item.getObjValAs? Nat "start")
      (← item.getObjValAs? Nat "stop") (← item.getObjValAs? Nat "available"))
  | "retained" =>
    return toJson (RetentionCheck.holds .beforeEnd (← item.getObjValAs? Nat "ordinal")
      (← item.getObjValAs? Nat "stop"))
  | "store" =>
    let stored ← item.getObjValAs? Nat "stored"
    let incoming ← item.getObjValAs? Nat "incoming"
    let agrees ← item.getObjValAs? Bool "agrees"
    let past := pastOf (← item.getObjValAs? Nat "available") stored
      (← item.getObjValAs? Bool "tail")
    return Json.mkObj [
      ("past", toJson past.rust),
      ("action", toJson (storeAction (← item.getObjValAs? Bool "recorded")
        (← item.getObjValAs? Bool "present") stored incoming agrees past).rust),
      ("holds", toJson (holds stored incoming agrees))]
  | "rebuild" =>
    let originals ← (← item.getObjValAs? (Array Json) "originals").mapM fun original => do
      match ← original.getArr? with
      | #[length, verifies] => pure (← length.getNat?, ← verifies.getBool?)
      | _ => throw "an original is a length and a flag"
    return toJson (rebuildFrom originals.toList)
  | _ => throw "unknown check"

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/conversations/generated.rs", rustSource ++ "\n" ++ containerRust),
  ("crates/ac-cli/src/conversations/spec/generated/ContainersRules.tla", containerTla)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] =>
    for (path, content) in artifacts do IO.FS.writeFile path content
    return 0
  | ["check-generated"] =>
    for (path, content) in artifacts do
      if (← IO.FS.readFile path) != content then
        (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run make generate and review the diff."
        return 1
    return 0
  | ["eval"] =>
    let input ← (← IO.getStdin).readToEnd
    let parsed ← IO.ofExcept (Json.parse input)
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM evaluate)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: conversationspec generate | check-generated | eval"
    return 2
