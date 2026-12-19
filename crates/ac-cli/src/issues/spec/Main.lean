import Emit
import Translate

open AcIssues

rust_module rules where
  emit_fn minimumAlternatives
  emit_fn modelHomes
  emit_fn handwrittenHome
  emit_type RuleRow
  emit_fn RuleRow.placed
  emit_fn enough
  emit_type Facts
  emit_type Rule
  emit_fn AcIssues.rules
  emit_fn Rule.holds
  emit_fn admits
  emit_type NoteRule
  emit_fn noteRules
  emit_fn NoteRule.holds
  emit_fn noRulesStatement
  emit_fn homeNames
  emit_fn Rule.remedy
  emit_fn Rule.reference
  emit_fn check
  emit_fn noteKey
  emit_fn noteValue
  emit_fn baselineName
  emit_fn NoteRule.errors
  emit_fn checkNote

private def outputSource : String := rustSource ++ rules.rust

private def outputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[Lean.toJson outputSource]]) ::
    ("artifact", pure [[Lean.toJson generated]]) :: rules.rustCases ++ [
    ("minimum", pure [[Lean.toJson minimumAlternatives]]),
    ("note_encoded", pure [[Lean.toJson ((Lean.toJson noteTemplate).compress)]]),
    ("design", pure [[Lean.toJson designTemplate]]),
    ("note", pure [[Lean.toJson noteTemplate]])
  ]
}

def main (args : List String) : IO UInt32 := do
  let outputs := [("crates/ac-cli/src/issues/generated.rs", outputSource),
    (".github/ISSUE_TEMPLATE/Design.md", designTemplate)]
  match args with
  | ["generate"] => Translate.generate outputs
  | ["check-generated"] => Translate.checkGenerated outputs
  | ["cases"] =>
    let cwd ← IO.currentDir
    let here := cwd.toString
    let path := if here.endsWith "/issues/spec" then "../generated.rs" else
      if here.endsWith "/crates/ac-cli" then "src/issues/generated.rs" else "crates/ac-cli/src/issues/generated.rs"
    let generated ← IO.FS.readFile path
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("issues", rules), ("generated-output::issues", outputCases generated)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: issuespec generate | check-generated | cases"
    return 2
