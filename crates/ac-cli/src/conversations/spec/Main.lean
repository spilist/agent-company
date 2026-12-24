import Contract
import Containers
import Lean
import Translate

open AcConversations
open Lean

rust_module rules where
  emit_fn launchHook
  emit_type Disposition
  emit_fn classify
  emit_type StoreAction
  emit_type Past
  emit_fn pastOf
  emit_fn storeAction

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/conversations/generated.rs", "// Generated from conversations/spec/Contract.lean and Containers.lean.\n" ++ rules.rust),
  ("crates/ac-cli/src/conversations/spec/generated/ContainersRules.tla", containerTla)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("conversations", rules)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: conversationspec generate | check-generated | cases"
    return 2
