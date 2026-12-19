import Contract
import Translate
open AcCompany

rust_module rules where
  emit_fn visible

private def outputSource : String :=
  "// Generated from company/spec/Contract.lean.\n" ++ rules.rust

private partial def normalizeRustAux (chars : List Char) (mode : Nat) (escaped : Bool)
    (output : List Char) : List Char :=
  match mode, escaped, chars with
  | _, _, [] => output
  | 1, _, '\n' :: rest =>
    if output.head? == some ' ' then normalizeRustAux rest 0 false output
    else normalizeRustAux rest 0 false (' ' :: output)
  | 1, _, _ :: rest => normalizeRustAux rest 1 false output
  | 2, _, '*' :: '/' :: rest => normalizeRustAux rest 0 false output
  | 2, _, _ :: rest => normalizeRustAux rest 2 false output
  | 3, true, char :: rest => normalizeRustAux rest 3 false (char :: output)
  | 3, false, '\\' :: rest => normalizeRustAux rest 3 true ('\\' :: output)
  | 3, false, '\"' :: rest => normalizeRustAux rest 0 false ('\"' :: output)
  | 3, false, char :: rest => normalizeRustAux rest 3 false (char :: output)
  | 0, _, '/' :: '/' :: rest => normalizeRustAux rest 1 false output
  | 0, _, '/' :: '*' :: rest => normalizeRustAux rest 2 false output
  | 0, _, '\"' :: rest => normalizeRustAux rest 3 false ('\"' :: output)
  | 0, _, char :: rest =>
    if char == ' ' || char == '\n' || char == '\t' || char == '\r' then
      if output.head? == some ' ' then normalizeRustAux rest 0 false output
      else normalizeRustAux rest 0 false (' ' :: output)
    else normalizeRustAux rest 0 false (char :: output)
  | _, _, _ :: rest => normalizeRustAux rest mode false output

private def normalizeRust (source : String) : String :=
  let withoutHelp := String.intercalate "\n" ((source.splitOn "\n").filter fun line =>
    (line.splitOn "let help =").length == 1)
  String.ofList (normalizeRustAux withoutHelp.toList 0 false [] |>.reverse)

private def outputCases (consumer generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[Lean.toJson outputSource]]) ::
    ("artifact", pure [[Lean.toJson generated]]) ::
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
    let consumer ← normalizeRust <$> IO.FS.readFile path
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
