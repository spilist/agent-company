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

private def outputSource : String :=
  "// Generated from workspace/schedule/spec/Schedule.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rustSource ++ rules.rust

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/workspace/schedule/generated.rs", outputSource),
  ("crates/ac-cli/src/workspace/schedule/spec/generated/ScheduleRules.tla", tlaSource)]

private def outputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[Lean.toJson outputSource]]) ::
    ("artifact", pure [[Lean.toJson generated]]) ::
    rules.rustCases ++ [
    ("tla", pure [[Lean.toJson tlaSource]]),
    ("tla_due", pure [[Lean.toJson tlaDue]]),
    ("tla_should_start", pure [[Lean.toJson tlaShouldStart]]),
    ("tla_uncertain", pure [[Lean.toJson tlaUncertain]]),
    ("tla_next_due", pure [[Lean.toJson tlaNextDue]])
  ]
}

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | ["schedule-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let now ← item.getObjValAs? Nat "now"
      let next ← item.getObjValAs? Nat "next"
      let dangling ← item.getObjValAs? Bool "dangling"
      return Json.mkObj [("due", toJson (due now next)),
        ("start", toJson (shouldStart (due now next) dangling)),
        ("uncertain", toJson (uncertain dangling)),
        ("next", toJson (nextDue now (← item.getObjValAs? Nat "interval")))])
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["cases"] =>
    let cwd ← IO.currentDir
    let here := cwd.toString
    let path := if here.endsWith "/schedule/spec" then "../generated.rs" else
      if here.endsWith "/crates/ac-cli" then "src/workspace/schedule/generated.rs" else "crates/ac-cli/src/workspace/schedule/generated.rs"
    let generated ← IO.FS.readFile path
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("schedule", rules), ("generated-output::schedule", outputCases generated)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: schedulespec generate | check-generated | rules | cases | schedule-eval"
    return 2
