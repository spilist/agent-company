import Contract
import Translate
open AcCompany

rust_module rules where
  emit_fn visible

private def outputSource : String :=
  "// Generated from company/spec/Contract.lean.\n" ++ rules.rust

private partial def normalizeRustAux (chars : List Char) (mode : Nat) (escaped : Bool)
    (blockDepth : Nat) (output : List Char) : List Char :=
  if blockDepth > 0 then
    match chars with
    | [] => output
    | '/' :: '*' :: rest =>
      normalizeRustAux rest mode false (blockDepth + 1) output
    | '*' :: '/' :: rest =>
      if blockDepth == 1 then normalizeRustAux rest 4 false 0 output
      else normalizeRustAux rest mode false (blockDepth - 1) output
    | _ :: rest => normalizeRustAux rest mode false blockDepth output
  else
    match mode, escaped, chars with
    | _, _, [] => output
    | 1, _, '\n' :: rest =>
      if output.head? == some ' ' then normalizeRustAux rest 0 false 0 output
      else normalizeRustAux rest 0 false 0 (' ' :: output)
    | 1, _, _ :: rest => normalizeRustAux rest 1 false 0 output
    | 3, true, char :: rest => normalizeRustAux rest 3 false 0 (char :: output)
    | 3, false, '\\' :: rest => normalizeRustAux rest 3 true 0 ('\\' :: output)
    | 3, false, '\"' :: rest => normalizeRustAux rest 0 false 0 ('\"' :: output)
    | 3, false, char :: rest => normalizeRustAux rest 3 false 0 (char :: output)
    | 4, _, char :: rest =>
      if output.head? == some ' ' then
        normalizeRustAux (char :: rest) 0 false 0 output
      else
        normalizeRustAux (char :: rest) 0 false 0 (' ' :: output)
    | 0, _, '/' :: '/' :: rest => normalizeRustAux rest 1 false 0 output
    | 0, _, '/' :: '*' :: rest => normalizeRustAux rest 2 false 1 output
    | 0, _, '\"' :: rest => normalizeRustAux rest 3 false 0 ('\"' :: output)
    | 0, _, char :: rest =>
      if char == ' ' || char == '\n' || char == '\t' || char == '\r' then
        if output.head? == some ' ' then normalizeRustAux rest 0 false 0 output
        else normalizeRustAux rest 0 false 0 (' ' :: output)
      else normalizeRustAux rest 0 false 0 (char :: output)
    | _, _, _ :: rest => normalizeRustAux rest mode false 0 output

private partial def afterHelpString (chars : List Char) (escaped : Bool) : List Char :=
  match chars with
  | [] => []
  | char :: rest =>
    if escaped then afterHelpString rest false
    else if char == '\\' then afterHelpString rest true
    else if char == '"' then rest
    else afterHelpString rest false

mutual
private partial def blankHelpInitializer (chars : List Char) : List Char :=
  match chars with
  | [] => []
  | char :: rest =>
    if char == ' ' || char == '\t' || char == '\n' || char == '\r' then
      blankHelpInitializer rest
    else if char == '"' then
      ' ' :: '"' :: '"' :: hideHelpStringAux (afterHelpString rest false) false false
    else
      ' ' :: hideHelpStringAux (char :: rest) false false

private partial def copyHelpString (chars : List Char) (escaped : Bool) : List Char :=
  match chars with
  | [] => []
  | char :: rest =>
    if escaped then
      char :: copyHelpString rest false
    else if char == '\\' then
      char :: copyHelpString rest true
    else if char == '"' then
      '"' :: hideHelpStringAux rest false false
    else
      char :: copyHelpString rest false

private partial def hideHelpStringAux (chars : List Char) (string escaped : Bool) : List Char :=
  match string, escaped, chars with
  | _, _, [] => []
  | true, true, char :: rest => char :: hideHelpStringAux rest true false
  | true, false, '\\' :: rest => '\\' :: hideHelpStringAux rest true true
  | true, false, '"' :: rest => '"' :: hideHelpStringAux rest false false
  | true, false, char :: rest => char :: hideHelpStringAux rest true false
  | false, _, '"' :: rest => '"' :: copyHelpString rest false
  | false, _, 'l' :: 'e' :: 't' :: ' ' :: 'h' :: 'e' :: 'l' :: 'p' :: ' ' :: '=' :: rest =>
      "let help =".toList ++ blankHelpInitializer rest
  | false, _, 'l' :: 'e' :: 't' :: ' ' :: 'h' :: 'e' :: 'l' :: 'p' :: '=' :: rest =>
      "let help =".toList ++ blankHelpInitializer rest
  | false, _, char :: rest => char :: hideHelpStringAux rest false false
end

private def hideHelpString (source : String) : String :=
  String.ofList (hideHelpStringAux source.toList false false)

private partial def skipRustSpaces : List Char → List Char
  | char :: rest =>
    if char == ' ' || char == '\n' || char == '\t' || char == '\r' then skipRustSpaces rest
    else char :: rest
  | [] => []

private def rustWord (char : Char) : Bool := char.isAlpha || char.isDigit || char == '_'

private def rustOperatorJoin (left right : Char) : Bool :=
  ["::", "..", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "<<", ">>", "+=", "-=", "*=",
   "/=", "%=", "^=", "&=", "|=", "//", "/*"].contains (String.ofList [left, right])

private def rustNeedsSpace (left right : Char) : Bool :=
  (rustWord left && rustWord right) ||
    rustOperatorJoin left right ||
    ((left.isDigit && right == '.') || (left == '.' && right.isDigit)) ||
    (right == '#' && rustWord left)

private partial def canonicalRustSpaces (chars : List Char) (mode : Nat) (escaped : Bool)
    (output : List Char) : List Char :=
  match mode, escaped, chars with
  | _, _, [] => output
  | 3, true, char :: rest => canonicalRustSpaces rest 3 false (char :: output)
  | 3, false, '\\' :: rest => canonicalRustSpaces rest 3 true ('\\' :: output)
  | 3, false, '\"' :: rest => canonicalRustSpaces rest 0 false ('\"' :: output)
  | 3, false, char :: rest => canonicalRustSpaces rest 3 false (char :: output)
  | _, _, char :: rest =>
    if char == ' ' || char == '\n' || char == '\t' || char == '\r' then
      let next := skipRustSpaces rest
      let keep := match output.head?, next.head? with
        | some left, some right => rustNeedsSpace left right
        | _, _ => false
      canonicalRustSpaces next 0 false (if keep then ' ' :: output else output)
    else if char == '\"' then
      canonicalRustSpaces rest 3 false ('\"' :: output)
    else
      canonicalRustSpaces rest 0 false (char :: output)

private def normalizeRust (source : String) : String :=
  let normalized := String.ofList (normalizeRustAux source.toList 0 false 0 [] |>.reverse)
  let hidden := String.ofList (normalizeRustAux (hideHelpString normalized).toList 0 false 0 [] |>.reverse)
  String.ofList (canonicalRustSpaces hidden.toList 0 false [] |>.reverse)

#guard normalizeRust "let mut json = false;" == normalizeRust "let mut json =/* note */false;"
#guard normalizeRust "if json {" == normalizeRust "if json{"
#guard normalizeRust "let value = \"old\";" != normalizeRust "let value = \"new\";"
#guard normalizeRust "a & &b" != normalizeRust "a&&b"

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
