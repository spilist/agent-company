import Contract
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
  | _ => throw "unknown check"

def main (args : List String) : IO UInt32 := do
  let path := "crates/ac-cli/src/conversations/generated.rs"
  match args with
  | ["generate"] =>
    IO.FS.writeFile path rustSource
    return 0
  | ["check-generated"] =>
    if (← IO.FS.readFile path) == rustSource then return 0
    (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run make generate and review the diff."
    return 1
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
