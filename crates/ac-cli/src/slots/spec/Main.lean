import Slots
import Translate
open AcSlots

rust_module rules where
  emit_fn defaultSlots
  emit_fn maximumSlots
  emit_fn validCount
  emit_fn defaultMegabytes
  emit_fn overgrown
  emit_type Action
  emit_fn step
  emit_fn releasable
  emit_fn choose

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/slots/generated.rs", "// Generated from slots/spec/Slots.lean.\n" ++
    "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rules.rust),
  ("crates/ac-cli/src/slots/spec/generated/SlotsRules.tla", tlaSource)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] =>
    for (path, content) in artifacts do IO.FS.writeFile path content
    return 0
  | ["check-generated"] =>
    for (path, content) in artifacts do
      if (← IO.FS.readFile path) != content then
        (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run cargo xtask generate."
        return 1
    return 0
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("slots", rules)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: slotspec generate | check-generated | rules | cases"
    return 2
