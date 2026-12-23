import Schedule
import Translate
open AcSchedule Lean

rust_module rules where
  emit_fn period
  emit_fn sameObservation
  emit_fn datesPickup
  emit_fn risk
  emit_fn followUp
  emit_fn includeGoal
  emit_fn departure
  emit_fn due
  emit_fn shouldStart
  emit_fn uncertain
  emit_fn maximumTime
  emit_fn nextDue
  emit_type Action
  emit_fn act

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/workspace/schedule/generated.rs", "// Generated from workspace/schedule/spec/Schedule.lean.\n" ++
    "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rustSource ++ rules.rust),
  ("crates/ac-cli/src/workspace/schedule/spec/generated/ScheduleRules.tla", tlaSource)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("schedule", rules)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: schedulespec generate | check-generated | rules | cases"
    return 2
