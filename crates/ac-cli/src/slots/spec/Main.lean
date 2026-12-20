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

private def outputSource : String :=
  "// Generated from slots/spec/Slots.lean.\n" ++
    "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rules.rust

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/slots/generated.rs", outputSource),
  ("crates/ac-cli/src/slots/spec/generated/SlotsRules.tla", tlaSource)]

private def outputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[Lean.toJson outputSource]]) ::
    ("artifact", pure [[Lean.toJson generated]]) ::
    ("tla", pure [[Lean.toJson tlaSource]]) :: rules.rustCases
}

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | ["cases"] =>
    let cwd ← IO.currentDir
    let here := cwd.toString
    let path := if here.endsWith "/slots/spec" then "../generated.rs" else
      if here.endsWith "/crates/ac-cli" then "src/slots/generated.rs" else "crates/ac-cli/src/slots/generated.rs"
    let generated ← IO.FS.readFile path
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("slots", rules), ("generated-output::slots", outputCases generated)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: slotspec generate | check-generated | rules | cases"
    return 2
