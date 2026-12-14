import Duty
import Translate
open AcDuty Lean

rust_module rules where
  emit_type SampleBasis
  emit_fn sampleBasis
  emit_type SampleDelivery
  emit_fn sampleDelivery
  emit_fn deferInvalid
  emit_fn retainRetiredBaseline
  emit_fn samplePaused
  emit_fn retryFull
  emit_fn retryFrozen
  emit_type SampleAction
  emit_fn sampleAction
  emit_fn defaultUnknownSeconds
  emit_fn maximumUnknownSeconds
  emit_fn defaultSettleSeconds
  emit_fn maximumSettleSeconds
  emit_fn countDays
  emit_fn keptDays
  emit_fn keptRows
  emit_fn kept
  emit_fn validUnknownSeconds
  emit_fn validSettleSeconds
  emit_fn settling
  emit_fn lasting
  emit_type Seen
  emit_type Cause
  emit_fn Cause.stored
  emit_type Change
  emit_fn change
  emit_fn outage
  emit_fn owner
  emit_type Telling
  emit_fn tell
  emit_fn tellOutage
  emit_type Placement
  emit_fn placed
  emit_fn label

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/workspace/duty/generated.rs", "// Generated from workspace/duty/spec/Duty.lean.\n" ++
    "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rustSource ++ rules.rust),
  ("crates/ac-cli/src/workspace/duty/spec/generated/DutyRules.tla", tlaSource)]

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
  | ["duty-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let age ← item.getObjValAs? Nat "age"
      let actor ← item.getObjValAs? String "actor"
      return Json.mkObj [
        ("key", toJson (dutyKey age actor)),
        ("allowed", toJson (keyAllowed actor.toList (← item.getObjValAs? String "key").toList)),
        ("hidden", toJson (hidden (← item.getObjValAs? Nat "code")))])
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("duty", rules)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: dutyspec generate | check-generated | rules | cases | duty-eval"
    return 2
