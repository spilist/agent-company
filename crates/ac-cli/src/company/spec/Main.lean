import Contract
import Translate
open AcCompany

rust_module rules where
  emit_fn visible

private def outputCases (consumer : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[Lean.toJson
    ("// Generated from company/spec/Contract.lean.\n" ++ rules.rust)]]) ::
    ("consumer_source", pure [[Lean.toJson consumer]]) :: rules.rustCases
}

def main (args : List String) : IO UInt32 := do
  let path := "crates/ac-cli/src/company/generated.rs"
  let source := "// Generated from company/spec/Contract.lean.\n" ++ rules.rust
  let artifacts := [(path, source)]
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["cases"] =>
    let cwd ← IO.currentDir
    let path := if cwd.toString.endsWith "/company/spec" then "../mod.rs" else "src/company/mod.rs"
    let consumer ← IO.FS.readFile path
    (← IO.getStdout).putStrLn (← IO.ofExcept
      (Translate.casesJson
        [("company", rules), ("generated-output::company", outputCases consumer)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: companyspec generate | check-generated | cases"
    return 2
