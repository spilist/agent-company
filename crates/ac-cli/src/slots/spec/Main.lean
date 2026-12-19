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

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/slots/generated.rs", "// Generated from slots/spec/Slots.lean.\n" ++
    "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rules.rust),
  ("crates/ac-cli/src/slots/spec/generated/SlotsRules.tla", tlaSource)]

private def outputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[Lean.toJson
    ("// Generated from slots/spec/Slots.lean.\n" ++
      "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rules.rust)]]) ::
    ("tla", pure [[Lean.toJson tlaSource]]) :: rules.rustCases
}

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("slots", rules), ("generated-output::slots", outputCases)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: slotspec generate | check-generated | rules | cases"
    return 2
