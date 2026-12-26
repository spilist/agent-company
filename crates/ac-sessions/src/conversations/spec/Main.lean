import Contract
import Containers
import Fault
import SourceOrigin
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
  emit_type Line
  emit_type Due
  emit_type FaultResult
  emit_type Reminder
  emit_fn faultForgotten
  emit_fn faultLineSeen
  emit_fn faultLinesAfter
  emit_fn faultObserved
  emit_fn faultAcknowledged
  emit_fn reminderObserved
  emit_fn reminderAcknowledged

def artifacts : List (String × String) := [
  ("crates/ac-sessions/src/conversations/generated.rs", "// Generated from conversations/spec/Contract.lean, Containers.lean and Fault.lean.\n" ++ rules.rust),
  ("crates/ac-sessions/src/source_inventory/generated.rs", AcSourceOrigin.rustSource),
  ("crates/ac-sessions/src/conversations/spec/generated/ContainersRules.tla", containerTla)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("conversations", rules), ("origin", AcSourceOrigin.rules)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: conversationspec generate | check-generated | cases"
    return 2
