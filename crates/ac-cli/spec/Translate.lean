import Translate.Sample
import Translate.Rust
open Lean Meta Elab Command

/-! Translates Lean definitions to Rust from their elaborated terms, so a rule has one text.
The translator is not proved: every translated definition is compared with its Lean original on
enumerated samples by one test. A construct no converted rule uses has no arm and fails the Lean
build. -/
namespace Translate

def generate (outputs : List (String × String)) : IO UInt32 := do
  for (path, content) in outputs do IO.FS.writeFile path content
  return 0

def checkGenerated (outputs : List (String × String)) : IO UInt32 := do
  for (path, content) in outputs do
    if (← IO.FS.readFile path) != content then
      (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run cargo xtask generate and review the diff."
      return 1
  return 0

/-- Indents lines by the braces that open and close them. -/
def indent (text : String) : String := Id.run do
  let mut depth := 0
  let mut out := ""
  for line in text.splitOn "\n" do
    let line := line.trimAscii.toString
    let opens := (line.toList.filter (· == '{')).length
    let closes := (line.toList.filter (· == '}')).length
    let leading := (line.toList.takeWhile (· == '}')).length
    out := out ++ String.ofList (List.replicate ((depth - leading) * 4) ' ') ++ line ++ "\n"
    depth := depth + opens - closes
  return out

def docs (name : Name) (pad : String := "") : MetaM String := do
  let some text ← findDocString? (← getEnv) name | return ""
  return String.join ((text.trimAscii.toString.splitOn "\n").map fun line => pad ++ "/// " ++ line.trimAscii.toString ++ "\n")

def reader (type : Ty) (index : String) : String :=
  if type.copy then s!"Case::read(&{index})" else s!"&<{type.owned}>::read(&{index})"

structure Emitted where
  source : String := ""
  tests : String := ""
  arms : List String := []
  cases : List String := []
  parts : List (String × Bool × String) := []

/-- The style lints translated text trips; correctness lints stay on. -/
def allowed : String := "#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]\n"

def emitFn (declName : Name) : MetaM (Emitted × Rule) := do
  let info ← getConstInfoDefn declName
  let env ← getEnv
  let prefixed := !declName.getPrefix.isAnonymous && (env.find? declName.getPrefix).any (· matches .inductInfo _)
  let rust := (if prefixed then snake declName.getPrefix.getString! ++ "_" else "") ++ snake declName.getString!
  let unfolded ← if ← isRecursiveDefinition declName then getUnfoldEqnFor? declName else pure none
  let over (k : Array Expr → Expr → M (String × String × Bool × Bool × String)) :
      M (String × String × Bool × Bool × String) :=
    match unfolded with
    | some equation => do
      forallTelescope (← getConstInfo equation).type fun params statement => do
        let some (_, _, body) := statement.eq? | throwError "Translate: {equation} is not an equation"
        k params body
    | none => lambdaTelescope info.value k
  let run : M (String × String × Bool × Bool × String) := over fun params body => do
    let types ← params.mapM typeOf
    let names ← (params.zip types).mapM fun (param, type) => bind param (if type.copy then .owned else .ref)
    let signature := ", ".intercalate ((names.zip types).toList.map fun (name, type) => s!"{name}: {type.param}")
    let result ← typeOf body
    let text := s!"pub fn {rust}({signature}) -> {result.owned} \{\n{← tail body}\n}\n"
    let call := ", ".intercalate (types.toList.zipIdx.map fun (type, i) => reader type s!"args[{i}]")
    let reads (leaf : Name) := params.anyM fun param => do holds (← inferType param) leaf
    return (text, s!"{quote rust} => {rust}({call}).show(),", ← reads ``Nat, ← reads ``String, rust)
  let ((text, arm, readsNats, readsStrs, rust), state) ← run.run { self := some (declName, rust) }
  let called := (info.value.getUsedConstants.toList.filterMap (ruleExt.getState env).find?)
  let nats := (state.nats ++ called.flatMap (·.nats)).eraseDups
  let strs := (state.strs ++ called.flatMap (·.strs)).eraseDups
  let around := if readsNats then
      (((baseNats ++ nats.flatMap fun n => [n - 1, n, n + 1]).filter (· < 2 ^ 64)).eraseDups).mergeSort (· ≤ ·) else baseNats
  let words := if readsStrs then (baseStrs ++ strs).eraseDups else baseStrs
  -- A single Nat has no Cartesian product. For a large table, exercise the
  -- entire byte domain as well as every boundary and the machine limits.
  let unary := info.type.isForall && info.type.bindingDomain!.isConstOf ``Nat &&
    !info.type.bindingBody!.isForall
  let limit := if unary then 256 else 12
  if around.length > limit || words.length > 8 then
    throwError "Translate: {declName} would be sampled at {around.length} numbers and {words.length} strings, over the limits of {limit} and 8"
  let around := if around.length > 12 then List.range 256 ++ around.filter (· ≥ 256) else around
  let pool := s!"\{ nats := {around}, strs := {repr words} }"
  let source := (← docs declName) ++ "#[rustfmt::skip]\n" ++ allowed ++ indent text
  return ({ source := source, arms := [arm], parts := [(rust, true, source)],
            cases := [s!"({quote rust}, Translate.Cases.rows {pool} (@_root_.{declName}))"] },
    { rust, nats, strs })

/-- The fields of each constructor as Rust types. -/
def constructors (type : Name) : MetaM (List (Name × List Ty)) := do
  let .inductInfo info ← getConstInfo type | throwError "Translate: {type} is not a data type"
  info.ctors.mapM fun ctor => do
    forallTelescope (← getConstInfo ctor).type fun fields _ => do
      return (ctor, ← fields.toList.mapM fun field => do toTy (← inferType field))

/-- The Lean sample instance and the Rust test reader of a data type. -/
def emitCase (type : Name) : CommandElabM String := do
  let ctors ← liftTermElabM (constructors type)
  let rust ← liftTermElabM (rustType type)
  let struct := isStructure (← getEnv) type
  let vars (count : Nat) := (List.range count).map fun i => s!"a{i}"
  let values := ", ".intercalate (ctors.map fun (ctor, fields) =>
    let held := vars fields.length
    let made := held.foldr (fun var inner => s!"List.flatMap (fun {var} => {inner}) l{var}")
      s!"[_root_.{ctor} {" ".intercalate held}]"
    if held.isEmpty then s!"pure {made}" else
      s!"(fun {" ".intercalate (held.map ("l" ++ ·))} => {made}) <$> " ++
        " <*> ".intercalate (held.map fun _ => "Translate.Sample.values pool"))
  let json := " ".intercalate (ctors.map fun (ctor, fields) =>
    let shown := (vars fields.length).map fun var => s!"Translate.Sample.json {var}"
    let shown := if struct then shown else s!"Lean.Json.str {quote (variant ctor)}" :: shown
    s!"| _root_.{ctor} {" ".intercalate (vars fields.length)} => Lean.Json.arr #[{", ".intercalate shown}]")
  let command := s!"instance : Translate.Sample _root_.{type} where\n  values {if ctors.all (·.2.isEmpty) then "_" else "pool"} := List.flatten <$> List.mapM id [{values}]\n  json {json}"
  match Parser.runParserCategory (← getEnv) `command command with
  | .ok parsed => elabCommand parsed
  | .error message => throwError "Translate: {message} in {command}"
  let env ← getEnv
  let fieldNames := if struct then (getStructureFields env type).toList.map fun field => snake field.getString! else []
  let (read, shown) := if struct then
      (s!"Self \{ {", ".intercalate (fieldNames.zipIdx.map fun (f, i) => s!"{f}: crate::test_lean::Case::read(&value[{i}])")} }",
       s!"serde_json::json!([{", ".intercalate (fieldNames.map fun f => s!"crate::test_lean::Case::show(&self.{f})")}])")
    else
      (s!"match value[0].as_str().unwrap() \{\n" ++ String.join (ctors.map fun (ctor, fields) =>
          let made := (List.range fields.length).map fun i => s!"crate::test_lean::Case::read(&value[{i + 1}])"
          s!"{quote (variant ctor)} => Self::{variant ctor}{if made.isEmpty then "" else s!"({", ".intercalate made})"},\n") ++
        "other => panic!(\"{other}\"),\n}",
       "match self {\n" ++ String.join (ctors.map fun (ctor, fields) =>
          let held := vars fields.length
          let shown := s!"{quote (variant ctor)}" :: held.map fun var => s!"crate::test_lean::Case::show({var})"
          s!"Self::{variant ctor}{if held.isEmpty then "" else s!"({", ".intercalate held})"} => serde_json::json!([{", ".intercalate shown}]),\n") ++ "}")
  return "#[cfg(test)]\n#[rustfmt::skip]\n" ++ indent (s!"impl crate::test_lean::Case for {rust} \{\n" ++
    s!"fn read(value: &serde_json::Value) -> Self \{\n{read}\n}\n" ++
    s!"fn show(&self) -> serde_json::Value \{\n{shown}\n}\n}\n")

def emitType (type : Name) (attributes : String) : CommandElabM Emitted := do
  let ctors ← liftTermElabM (constructors type)
  let rust ← liftTermElabM (rustType type)
  let env ← getEnv
  let struct := isStructure env type
  let copy := !struct && ctors.all fun (_, fields) => fields.all (·.copy)
  let (derived, attributes) := match attributes.splitOn ")]\n" with
    | first :: rest =>
      if first.startsWith "#[derive(" then (", " ++ String.ofList (first.toList.drop 9), ")]\n".intercalate rest)
      else ("", attributes)
    | [] => ("", attributes)
  let header := (← liftTermElabM (docs type)) ++
    s!"#[derive(Debug, Clone, {if copy then "Copy, " else ""}PartialEq, Eq{derived})]\n" ++
    (if attributes.isEmpty then "" else attributes ++ "\n")
  let body ← if struct then do
      let fields := (getStructureFields env type).toList
      let lines ← (fields.zip ctors.head!.2).mapM fun (field, fieldType) => do
        return (← liftTermElabM (docs (type ++ field) "    ")) ++ s!"    pub {snake field.getString!}: {fieldType.owned},\n"
      pure (s!"pub struct {rust} \{\n" ++ String.join lines ++ "}\n\n")
    else do
      let lines ← ctors.mapM fun (ctor, fields) => do
        return (← liftTermElabM (docs ctor "    ")) ++ s!"    {variant ctor}" ++
          (if fields.isEmpty then "" else s!"({", ".intercalate (fields.map (·.owned))})") ++ ",\n"
      pure (s!"pub enum {rust} \{\n" ++ String.join lines ++ "}\n\n")
  let source := header ++ body
  return { source, tests := ← emitCase type, parts := [(rust, false, source)] }

/-- The Rust struct holding one fact per constructor of an enumeration, for rules that read facts
as a function from it, with the Lean samples of such functions. -/
def emitFacts (guard : Name) : CommandElabM Emitted := do
  let ctors := (← liftTermElabM (constructors guard)).map (·.1)
  let rust ← liftTermElabM (rustType guard)
  let fields := ctors.map fun ctor => snake ctor.getString!
  let index := " ".intercalate (ctors.zipIdx.map fun (ctor, i) => s!"| _root_.{ctor} => {i}")
  let shown := ", ".intercalate (ctors.map fun ctor => s!"Lean.toJson (facts _root_.{ctor})")
  let command := s!"instance : Translate.Sample (_root_.{guard} → Bool) where\n" ++
    s!"  values _ := pure <| (Translate.assignments {ctors.length}).map fun bits guard => bits.getD (match guard with {index}) false\n" ++
    s!"  json facts := Lean.Json.arr #[{shown}]"
  match Parser.runParserCategory (← getEnv) `command command with
  | .ok parsed => elabCommand parsed
  | .error message => throwError "Translate: {message} in {command}"
  let source := "/// The facts a decision reads, one for each guard.\n#[derive(Debug, Clone, Default, PartialEq, Eq)]\npub struct Facts {\n" ++
    String.join (fields.map fun field => s!"    pub {field}: bool,\n") ++ "}\n\n" ++
    "#[rustfmt::skip]\n" ++ indent (s!"impl Facts \{\n#[allow(dead_code)]\npub fn get(&self, guard: {rust}) -> bool \{\nmatch guard \{\n" ++
      String.join ((ctors.zip fields).map fun (ctor, field) => s!"{rust}::{variant ctor} => self.{field},\n") ++ "}\n}\n}\n")
  let tests := "#[cfg(test)]\n#[rustfmt::skip]\n" ++ indent ("impl crate::test_lean::Case for Facts {\n" ++
    s!"fn read(value: &serde_json::Value) -> Self \{\nSelf \{ {", ".intercalate (fields.zipIdx.map fun (f, i) => s!"{f}: crate::test_lean::Case::read(&value[{i}])")} }\n}\n" ++
    s!"fn show(&self) -> serde_json::Value \{\nserde_json::json!([{", ".intercalate (fields.map fun f => s!"self.{f}")}])\n}\n}\n")
  return { source, tests, parts := [("facts_" ++ rust, false, source)] }

declare_syntax_cat rust_item
/-- Declares the Rust `Facts` struct of an enumeration of guards. -/
syntax "emit_facts " ident : rust_item
/-- Declares the Rust type of a Lean data type; the string holds further attribute lines. -/
syntax "emit_type " ident (str)? : rust_item
/-- Names the handwritten Rust type a Lean data type stands for. -/
syntax "emit_foreign " ident " as " ident : rust_item
/-- Translates a Lean definition to a Rust function. -/
syntax "emit_fn " ident : rust_item

/-- Defines a `Translate.Module` holding the Rust for the listed types and definitions. -/
elab "rust_module " module:ident " where " items:rust_item* : command => do
  let mut all : Emitted := {}
  for item in items do
    let emitted ← match item with
      | `(rust_item| emit_type $type:ident $[$attributes:str]?) => do
        let name ← liftCoreM (realizeGlobalConstNoOverloadWithInfo type)
        emitType name ((attributes.map (·.getString)).getD "")
      | `(rust_item| emit_foreign $type:ident as $rust:ident) => do
        let name ← liftCoreM (realizeGlobalConstNoOverloadWithInfo type)
        modifyEnv (typeExt.addEntry · (name, rust.getId.getString!))
        pure { tests := ← emitCase name }
      | `(rust_item| emit_facts $guard:ident) => do
        emitFacts (← liftCoreM (realizeGlobalConstNoOverloadWithInfo guard))
      | `(rust_item| emit_fn $rule:ident) => do
        let name ← liftCoreM (realizeGlobalConstNoOverloadWithInfo rule)
        let (emitted, registered) ← liftTermElabM (emitFn name)
        modifyEnv (ruleExt.addEntry · (name, registered))
        pure emitted
      | _ => throwUnsupportedSyntax
    if let some arm := emitted.arms.find? fun arm => all.arms.any fun known => (known.splitOn " =>").head! == (arm.splitOn " =>").head! then
      throwError "Translate: two definitions share the Rust name in {arm}"
    all := { source := all.source ++ emitted.source, tests := all.tests ++ emitted.tests,
             arms := all.arms ++ emitted.arms, cases := all.cases ++ emitted.cases,
             parts := all.parts ++ emitted.parts }
  let tests := all.tests ++ "#[cfg(test)]\n#[rustfmt::skip]\n" ++ indent (
    "pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {\n" ++
    "use crate::test_lean::Case;\nSome(match name {\n" ++ "\n".intercalate all.arms ++ "\n_ => return None,\n})\n}")
  let cases ← match Parser.runParserCategory (← getEnv) `term s!"[{", ".intercalate all.cases}]" with
    | .ok parsed => pure (⟨parsed⟩ : TSyntax `term)
    | .error message => throwError "Translate: {message}"
  let source := Syntax.mkStrLit all.source
  let tests := Syntax.mkStrLit tests
  let parts := s!"[{", ".intercalate (all.parts.map fun (name, sampled, source) => s!"({repr name}, {sampled}, {repr source})")}]"
  let parts ← match Parser.runParserCategory (← getEnv) `term parts with
    | .ok parsed => pure (⟨parsed⟩ : TSyntax `term)
    | .error message => throwError "Translate: {message}"
  elabCommand (← `(def $module : Translate.Module :=
    { source := $source, tests := $tests, cases := fun _ => $cases, parts := $parts }))

end Translate
