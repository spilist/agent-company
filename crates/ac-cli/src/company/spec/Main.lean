import Contract
import Translate
open AcCompany

rust_module rules where
  emit_fn visible

def main (args : List String) : IO UInt32 := do
  let path := "crates/ac-cli/src/company/generated.rs"
  let source := "// Generated from company/spec/Contract.lean.\n" ++ rules.rust
  match args with
  | ["generate"] => IO.FS.writeFile path source; return 0
  | ["check-generated"] =>
    if (← IO.FS.readFile path) == source then return 0
    (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run cargo xtask generate."
    return 1
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("company", rules)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: companyspec generate | check-generated | cases"
    return 2
