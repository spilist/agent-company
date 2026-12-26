import Slots
import Translate
open AcSlots

rust_module rules where
  emit_fn defaultSlots
  emit_fn maximumSlots
  emit_fn validCount
  emit_fn defaultMegabytes
  emit_fn overgrown
  emit_fn clearRemainder
  emit_type Action
  emit_fn step
  emit_fn releasable
  emit_fn choose
  emit_fn vacancies
  emit_fn vacancyNote
  emit_fn trustAdd
  emit_fn trustRemove

def artifacts : List (String × String) := [
  ("crates/ac-sessions/src/slots/generated.rs", "// Generated from slots/spec/Slots.lean.\n" ++
    "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rules.rust),
  ("crates/ac-sessions/src/slots/spec/generated/SlotsRules.tla", tlaSource)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("slots", rules)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: slotspec generate | check-generated | cases"
    return 2
