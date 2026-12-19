import Contract
import Translate
open AcCompany

rust_module rules where
  emit_fn visible

private def outputSource : String :=
  "// Generated from company/spec/Contract.lean.\n" ++ rules.rust

private def consumerFunction (source : String) : String :=
  match source.splitOn "fn project<'a>" with
  | [] => ""
  | _ :: rest =>
    let body := "fn project<'a>" ++ String.intercalate "fn project<'a>" rest
    match body.splitOn "\npub fn run" with
    | part :: _ => part
    | [] => ""

private def outputCases (consumer generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[Lean.toJson generated]]) ::
    ("consumer_source", pure [[Lean.toJson consumer]]) :: rules.rustCases
}

def main (args : List String) : IO UInt32 := do
  let path := "crates/ac-cli/src/company/generated.rs"
  let artifacts := [(path, outputSource)]
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["cases"] =>
    let cwd ← IO.currentDir
    let here := cwd.toString
    let path := if here.endsWith "/company/spec" then "../mod.rs" else
      if here.endsWith "/crates/ac-cli" then "src/company/mod.rs" else "crates/ac-cli/src/company/mod.rs"
    let consumer ← consumerFunction <$> IO.FS.readFile path
    let generatedPath := if here.endsWith "/company/spec" then "../generated.rs" else
      if here.endsWith "/crates/ac-cli" then "src/company/generated.rs" else "crates/ac-cli/src/company/generated.rs"
    let generated ← IO.FS.readFile generatedPath
    (← IO.getStdout).putStrLn (← IO.ofExcept
      (Translate.casesJson
        [("company", rules), ("generated-output::company", outputCases consumer generated)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: companyspec generate | check-generated | cases"
    return 2
