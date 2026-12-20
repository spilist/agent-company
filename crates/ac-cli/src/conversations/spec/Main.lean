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

private def outputSource : String :=
  "// Generated from conversations/spec/Contract.lean and Containers.lean.\n" ++ rules.rust

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/conversations/generated.rs", outputSource),
  ("crates/ac-cli/src/conversations/spec/generated/ContainersRules.tla", containerTla)]

private def outputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson outputSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    ("tla", pure [[toJson containerTla]]) :: rules.rustCases
}

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["cases"] =>
    let cwd ← IO.currentDir
    let here := cwd.toString
    let path := if here.endsWith "/conversations/spec" then "../generated.rs" else
      if here.endsWith "/crates/ac-cli" then "src/conversations/generated.rs" else "crates/ac-cli/src/conversations/generated.rs"
    let generated ← IO.FS.readFile path
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("conversations", rules), ("generated-output::conversations", outputCases generated)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: conversationspec generate | check-generated | cases"
    return 2
