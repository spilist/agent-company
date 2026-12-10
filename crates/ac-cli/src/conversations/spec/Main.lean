import Contract
import Containers
import Lean
import Translate

open AcConversations
open Lean

rust_module rules where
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

rust_module ancestry where
  emit_type AncestorStep
  emit_fn ancestorStep
  emit_fn sourceMember

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/conversations/generated.rs", "// Generated from conversations/spec/Contract.lean and Containers.lean.\n" ++ rules.rust),
  ("crates/ac-agents/src/ancestry_generated.rs", "// Generated from conversations/spec/Contract.lean.\n" ++ ancestry.rust.replace "#[cfg(test)]" "#[cfg(any())]"),
  ("crates/ac-cli/src/conversations/ancestry_generated.rs", "// Generated from conversations/spec/Contract.lean.\n" ++ ancestry.rust),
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
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("conversations", rules), ("ancestry", ancestry)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: conversationspec generate | check-generated | cases"
    return 2
