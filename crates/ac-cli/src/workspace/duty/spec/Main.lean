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
  emit_fn sampleLimit
  emit_fn sampleStart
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

/-- Compare the compiled wrappers with Lean results, including names that contain
delimiters and numbers at both ends of the Rust type. -/
private def bridgeCases :=
  [0, 33, 34, 35, 36, 37, 18446744073709551615].flatMap fun age =>
    ["worker-a", "worker-b", "controller", "a", "a-occurrence-1", "한-2"].map fun actor =>
      let own := dutyKey age actor
      let keys := [own, dutyKey age "worker-b", dutyKey age "a-occurrence-1",
        s!"duty-occurrence--{actor}", s!"duty-{actor}", s!"request-{age}",
        s!"duty-occurrence-{age}{actor}", s!"duty-occurrence-１-{actor}"]
      (age, actor, own, keys.map fun key => (key, keyAllowed actor.toList key.toList))

private def bridge : String :=
  let quote (s : String) := (Lean.Json.str s).compress
  let cases := bridgeCases.map fun (age, actor, own, keys) =>
      let row := keys.map fun (key, allowed) => s!"({quote key}, {allowed})"
      s!"        ({age}u64, {quote actor}, {quote own}, [{String.intercalate ", " row}]),"
  "#[test]\n#[rustfmt::skip]\nfn duty_bridge() {\n" ++
  "    let points = [" ++ String.intercalate ", " (hiddenPoints.map toString) ++ "];\n" ++
  "    assert!((char::MIN..=char::MAX).filter(|&c| hidden(c)).map(u32::from).eq(points));\n" ++
  "    for (age, actor, own, cases) in [\n" ++ String.intercalate "\n" cases ++
  r#"
    ] {
        assert_eq!(duty_key(age, actor), own);
        for (key, allowed) in cases {
            assert_eq!(key_allowed(actor, key), allowed, "{actor} {key}");
        }
    }
}

"#

private def bridgeRules : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("duty_key", pure (bridgeCases.map fun (age, actor, own, _) =>
      [toJson age, toJson actor, toJson own])),
    ("key_allowed", pure (bridgeCases.flatMap fun (_, actor, _, keys) =>
      keys.map fun (key, allowed) => [toJson actor, toJson key, toJson allowed])),
    ("reserved_prefix", pure [[toJson (String.ofList reservedPrefix)]]),
    ("key_prefix", pure [[toJson (String.ofList keyPrefix)]]),
    ("hidden_ranges", pure (hiddenRanges.map fun (low, high) => [toJson low, toJson high]))
  ]
}

private def outputSource : String :=
  "// Generated from workspace/duty/spec/Duty.lean.\n" ++
    "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++
    rustSource ++ bridge ++ rules.rust

private def outputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson outputSource]]) ::
    ("artifact", pure [[toJson generated]]) :: rules.rustCases ++ [
    ("manual_duty_key", pure [[toJson dutyKeyRust]]),
    ("manual_key_allowed", pure [[toJson keyAllowedRust]]),
    ("manual_hidden", pure [[toJson hiddenRust]]),
    ("manual_bridge", pure [[toJson bridge]]),
    ("tla", pure [[toJson tlaSource]]),
    ("tla_change", pure [[toJson tlaChange]]),
    ("tla_outage", pure [[toJson tlaOutage]]),
    ("tla_tell", pure [[toJson tlaTell]])
  ]
}

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/workspace/duty/generated.rs", outputSource),
  ("crates/ac-cli/src/workspace/duty/spec/generated/DutyRules.tla", tlaSource)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | ["cases"] =>
    let cwd ← IO.currentDir
    let here := cwd.toString
    let path := if here.endsWith "/duty/spec" then "../generated.rs" else
      if here.endsWith "/crates/ac-cli" then "src/workspace/duty/generated.rs" else "crates/ac-cli/src/workspace/duty/generated.rs"
    let generated ← IO.FS.readFile path
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("duty", rules), ("duty", bridgeRules), ("generated-output::duty", outputCases generated)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: dutyspec generate | check-generated | rules | cases"
    return 2
