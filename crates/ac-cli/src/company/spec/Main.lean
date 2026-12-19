import Contract
import Translate
open AcCompany

rust_module rules where
  emit_fn visible

private def outputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[Lean.toJson
    ("// Generated from company/spec/Contract.lean.\n" ++ rules.rust)]]) :: rules.rustCases
}

def main (args : List String) : IO UInt32 := do
  let path := "crates/ac-cli/src/company/generated.rs"
  let source := "// Generated from company/spec/Contract.lean.\n" ++ rules.rust
  let artifacts := [(path, source)]
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept
      (Translate.casesJson [("company", rules), ("generated-output::company", outputCases)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: companyspec generate | check-generated | cases"
    return 2
