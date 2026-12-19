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
  emit_type HeadAction
  emit_fn classifyHead
  emit_type RangeCheck
  emit_fn RangeCheck.holds
  emit_fn rangeChecks
  emit_fn validRange
  emit_type RetentionCheck
  emit_fn RetentionCheck.holds
  emit_fn beforeCut
  emit_type StoreAction
  emit_type Past
  emit_fn pastOf
  emit_fn storeAction
  emit_fn holds
  emit_fn rebuildFrom

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/conversations/generated.rs", "// Generated from conversations/spec/Contract.lean and Containers.lean.\n" ++ rules.rust),
  ("crates/ac-cli/src/conversations/spec/generated/ContainersRules.tla", containerTla)]

private def outputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson
    ("// Generated from conversations/spec/Contract.lean and Containers.lean.\n" ++ rules.rust)]]) ::
    ("tla", pure [[toJson containerTla]]) :: rules.rustCases
}

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("conversations", rules), ("generated-output::conversations", outputCases)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: conversationspec generate | check-generated | cases"
    return 2
