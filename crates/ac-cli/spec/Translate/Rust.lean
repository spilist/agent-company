import Lean
open Lean Meta

/-! The Rust form of types, expressions and patterns. Each arm is reached by a converted rule; an
arm is added together with the rule that needs it, so a construct without one fails the Lean build. -/
namespace Translate

structure Rule where
  rust : String
  nats : List Nat
  strs : List String
  deriving Inhabited

initialize ruleExt : SimplePersistentEnvExtension (Name × Rule) (NameMap Rule) ←
  registerSimplePersistentEnvExtension {
    addEntryFn := fun map (name, rule) => map.insert name rule
    addImportedFn := fun imported => imported.foldl (fun map entries => entries.foldl (fun map (name, rule) => map.insert name rule) map) {} }

initialize typeExt : SimplePersistentEnvExtension (Name × String) (NameMap String) ←
  registerSimplePersistentEnvExtension {
    addEntryFn := fun map (name, rust) => map.insert name rust
    addImportedFn := fun imported => imported.foldl (fun map entries => entries.foldl (fun map (name, rust) => map.insert name rust) map) {} }

def snake (name : String) : String :=
  String.ofList (name.toList.foldl (fun out c =>
    out ++ (if c.isUpper && !out.isEmpty then ['_', c.toLower] else [c.toLower])) [])

def variant (name : Name) : String := name.getString!.capitalize

def keywords : List String := ["abstract", "as", "async", "await", "become", "box", "break", "const",
  "continue", "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
  "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
  "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof", "unsafe",
  "unsized", "use", "virtual", "where", "while", "yield"]

def quote (text : String) : String :=
  "\"" ++ String.join (text.toList.map fun c =>
    if c == '"' then "\\\"" else if c == '\\' then "\\\\" else if c == '\n' then "\\n" else if c == '\r' then "\\r" else c.toString) ++ "\""

inductive Ty where
  | bool | nat | str
  | opt (item : Ty) | list (item : Ty) | pair (first second : Ty)
  | data (rust : String) (copy : Bool)
  deriving Inhabited

def Ty.copy : Ty → Bool
  | .bool | .nat => true
  | .str | .list _ => false
  | .opt item => item.copy
  | .pair first second => first.copy && second.copy
  | .data _ copy => copy

def Ty.owned : Ty → String
  | .bool => "bool" | .nat => "u64" | .str => "String"
  | .opt item => s!"Option<{item.owned}>"
  | .list item => s!"Vec<{item.owned}>"
  | .pair first second => s!"({first.owned}, {second.owned})"
  | .data rust _ => rust

def Ty.param : Ty → String
  | .str => "&str"
  | .list item => s!"&[{item.owned}]"
  | type => if type.copy then type.owned else "&" ++ type.owned

def rustType (name : Name) : MetaM String := do
  return ((typeExt.getState (← getEnv)).find? name).getD name.getString!

partial def toTy (type : Expr) : MetaM Ty := do
  let type ← whnfR type
  match type.getAppFn.constName?, type.getAppArgs with
  | some ``Bool, _ => return .bool
  | some ``Nat, _ => return .nat
  | some ``String, _ => return .str
  | some ``Option, #[item] =>
    if let .opt _ ← toTy item then throwError "Translate: {type} nests options, which one sample encoding cannot tell apart"
    return .opt (← toTy item)
  | some ``List, #[item] => return .list (← toTy item)
  | some ``Prod, #[first, second] => return .pair (← toTy first) (← toTy second)
  | some name, #[] =>
    let .inductInfo info ← getConstInfo name | throwError "Translate: {type} is not a data type"
    let copy ← if isStructure (← getEnv) name then pure false else
      info.ctors.allM fun ctor => do
        forallTelescope (← getConstInfo ctor).type fun fields _ =>
          fields.allM fun field => do return (← toTy (← inferType field)).copy
    return .data (← rustType name) copy
  | _, _ =>
    if let .forallE _ domain (.const ``Bool _) _ := type then
      if let .data _ true ← toTy domain then return .data "Facts" false
    throwError "Translate: the type {type} has no Rust form"

/-- Whether a value of `type` holds one of `leaf` anywhere inside it. -/
partial def holds (type : Expr) (leaf : Name) (seen : List Name := []) : MetaM Bool := do
  let type ← whnfR type
  if let .forallE _ domain range _ := type then return (← holds domain leaf seen) || (← holds range leaf seen)
  let some name := type.getAppFn.constName? | return false
  if name == leaf then return true
  if ← type.getAppArgs.anyM (holds · leaf seen) then return true
  let some (.inductInfo info) := (← getEnv).find? name | return false
  if seen.contains name then return false
  info.ctors.anyM fun ctor => do
    forallTelescope (← getConstInfo ctor).type fun fields _ =>
      fields.anyM fun field => do holds (← inferType field) leaf (name :: seen)

/-- Drops parentheses that enclose the whole expression. -/
def bare (text : String) : String := Id.run do
  let chars := text.toList
  unless chars.head? == some '(' do return text
  let mut depth := 0
  for (c, i) in chars.zipIdx do
    if c == '(' then depth := depth + 1
    if c == ')' then depth := depth - 1
    if depth == 0 && i + 1 < chars.length then return text
  return String.ofList ((chars.drop 1).dropLast)

/-- How a Rust variable holds its Lean value. -/
inductive Kind where
  | owned | ref | refCopy

structure State where
  vars : List (FVarId × String × Kind) := []
  nats : List Nat := []
  strs : List String := []
  /-- The definition being translated and its Rust name, for its calls to itself. -/
  self : Option (Name × String) := none

abbrev M := StateT State MetaM

/-- The Rust function a constant is emitted as, if it is. -/
def emitted (fn : Name) : M (Option String) := do
  if let some (_, rust) := (← get).self.filter (·.1 == fn) then return some rust
  return ((ruleExt.getState (← getEnv)).find? fn).map (·.rust)

def bind (var : Expr) (kind : Kind) : M String := do
  let base := snake ((← var.fvarId!.getUserName).eraseMacroScopes.getString!)
  let base := if keywords.contains base then base ++ "_" else base
  let rules := (ruleExt.getState (← getEnv)).foldl (fun names _ rule => rule.rust :: names) []
  if rules.contains base || (← get).self.any (·.2 == base) then
    throwError "Translate: the variable {base} has the name of an emitted function; rename it"
  let taken := (← get).vars.map (·.2.1)
  let name := ((List.range 100).map fun i => if i == 0 then base else s!"{base}_{i}").find? (!taken.contains ·)
  let name := name.getD base
  modify fun state => { state with vars := (var.fvarId!, name, kind) :: state.vars }
  return name

def typeOf (e : Expr) : M Ty := do toTy (← inferType e)

/-- Fails unless `==` at this type decides equality, as Rust's derived `==` does. -/
def lawful (type inst : Expr) : M Unit := do
  let law := mkApp2 (mkConst ``LawfulBEq [← getDecLevel type]) type inst
  unless (← synthInstance? law).isSome do
    throwError "Translate: == on {type} is not known to decide equality; derive DecidableEq without BEq"

/-- Fails unless an ordering is the library's own on numbers, as Rust's operator is. -/
def numeric (type inst : Expr) : M Unit := do
  let env ← getEnv
  let own := (inst.getAppFn.constName?.bind env.getModuleIdxFor?).any fun index =>
    env.header.moduleNames[index.toNat]!.getRoot == `Init
  unless type.isConstOf ``Nat && own do
    throwError "Translate: the ordering on {type} given by {inst} has no Rust form"

/-- How a closure receives its item: by value, by reference, or by a reference to a reference. -/
inductive Passing where
  | value | ref | refRef

mutual

/-- A Rust expression for the owned value of `e`. -/
partial def tr (e : Expr) : M String := do
  let e := e.consumeMData.headBeta
  if e.isFVar then
    let some (_, name, kind) := (← get).vars.find? (·.1 == e.fvarId!)
      | throwError "Translate: {e} is not bound"
    return match kind with
      | .owned => name | .ref => name ++ ".to_owned()" | .refCopy => s!"(*{name})"
  if let .lit (.strVal s) := e then
    modify fun state => { state with strs := s :: state.strs }
    return quote s ++ ".to_owned()"
  if e.isAppOf ``ite || (← matchMatcherApp? e).isSome then return "(" ++ (← tail e) ++ ")"
  let args := e.getAppArgs
  if e.getAppFn.isFVar && args.size == 1 then
    let facts ← place e.getAppFn
    if let .const guard _ := args[0]! then return s!"{facts}.{snake guard.getString!}"
    return s!"{facts}.get({← tr args[0]!})"
  let .const fn _ := e.getAppFn | throwError "Translate: {e} has no Rust form"
  let two (op : String) (a b : Expr) : M String := do return s!"({← tr a} {op} {← tr b})"
  match fn, args with
  | ``OfNat.ofNat, #[_, .lit (.natVal n), _] =>
    unless n < 2 ^ 64 do throwError "Translate: the number {n} does not fit a u64"
    modify fun state => { state with nats := n :: state.nats }
    return toString n
  | ``Bool.and, #[a, b] => two "&&" a b
  | ``Bool.or, #[a, b] => two "||" a b
  | ``Bool.not, #[a] => return s!"!{← tr a}"
  | ``Bool.true, #[] => return "true"
  | ``Bool.false, #[] => return "false"
  | ``BEq.beq, #[type, inst, a, b] => lawful type inst *> equal a b
  | ``Decidable.decide, #[p, _] => prop p
  | ``Max.max, #[type, inst, a, b] => numeric type inst *> return s!"{← tr a}.max({bare (← tr b)})"
  | ``ToString.toString, #[type, inst, a] => numeric type inst *> return s!"{← tr a}.to_string()"
  | ``String.intercalate, #[separator, items] => return s!"{← place items}.join(&{← tr separator})"
  | ``HAdd.hAdd, #[type, _, _, inst, a, b] =>
    numeric type inst *> return s!"{← tr a}.checked_add({bare (← tr b)}).expect(\"a number past a u64\")"
  | ``HSub.hSub, #[type, _, _, inst, a, b] =>
    numeric type inst *> return s!"{← tr a}.saturating_sub({bare (← tr b)})"
  | ``HAppend.hAppend, #[_, _, _, _, a, b] => return s!"[{← tr a}, {← tr b}].concat()"
  | ``Option.some, #[_, a] => return s!"Some({bare (← tr a)})"
  | ``Option.none, #[_] => return "None"
  | ``Option.isSome, #[_, option] => return s!"{← place option}.is_some()"
  | ``Option.isNone, #[_, option] => return s!"{← place option}.is_none()"
  | ``List.cons, #[_, head, rest] =>
    let mut items := #[head]
    let mut rest := rest
    while rest.isAppOfArity ``List.cons 3 do
      items := items.push rest.appFn!.appArg!
      rest := rest.appArg!
    unless rest.isAppOf ``List.nil do throwError "Translate: {e} has no Rust form"
    return s!"vec![{", ".intercalate (← items.toList.mapM tr)}]"
  | ``List.all, #[_, items, f] => iterate items f .ref "all" ""
  | ``List.any, #[_, items, f] => iterate items f .ref "any" ""
  | ``List.filter, #[_, f, items] => iterate items f .refRef "filter" ".cloned().collect::<Vec<_>>()"
  | ``List.map, #[_, _, f, items] => iterate items f .ref "map" ".collect::<Vec<_>>()"
  | ``List.flatMap, #[_, _, f, items] => iterate items f .ref "flat_map" ".collect::<Vec<_>>()"
  | ``List.findSome?, #[_, _, f, items] => iterate items f .ref "find_map" ""
  | ``List.foldl, #[_, _, f, start, items] =>
    let .lam total type (.lam item itemType body _) _ := f | throwError "Translate: the fold step {f} is not written as a function of two"
    withLocalDeclD total type fun reached => withLocalDeclD item itemType fun next => do
      let copy := (← toTy itemType).copy
      let total ← bind reached .owned
      let item ← bind next (if copy then .owned else .ref)
      let body ← tr (body.instantiateRev #[reached, next])
      return s!"{← place items}.iter().fold({bare (← tr start)}, |{total}, {if copy then "&" else ""}{item}| {body})"
  | ``List.find?, #[_, f, items] => iterate items f .refRef "find" ".cloned()"
  | ``List.findIdx?, #[_, f, items] => iterate items f .ref "position" ".map(|index| index as u64)"
  | ``List.contains, #[type, inst, items, item] =>
    lawful type inst
    if (← toTy type).copy then return s!"{← place items}.contains(&{← tr item})"
    withLocalDeclD `candidate type fun candidate => do
      let name ← bind candidate .ref
      return s!"{← place items}.iter().any(|{name}| *{name} == *{← place item})"
  | ``List.nil, _ => return "vec![]"
  | ``List.isEmpty, #[_, items] => return s!"{← place items}.is_empty()"
  | ``List.length, #[_, items] => return s!"({← tr items}.len() as u64)"
  | ``Option.toList, #[_, option] => return s!"{← tr option}.into_iter().collect::<Vec<_>>()"
  | ``Option.any, #[_, f, option] => optional option f .value "is_some_and"
  | ``Option.filter, #[_, f, option] => optional option f .ref "filter"
  | ``Prod.mk, #[_, _, first, second] => return s!"(({← tr first}, {← tr second}))"
  | _, _ =>
    if let some rust ← emitted fn then
      return s!"{rust}({", ".intercalate ((← args.toList.mapM place).map bare)})"
    if let some read ← projection e then
      return if (← typeOf e).copy then read else read ++ ".to_owned()"
    if let some (.ctorInfo ctor) := (← getEnv).find? fn then
      if args.size == ctor.numParams + ctor.numFields && isStructure (← getEnv) ctor.induct then
        let fields := (getStructureFields (← getEnv) ctor.induct).toList.map fun field => snake field.getString!
        let values := (← (args.extract ctor.numParams args.size).toList.mapM tr).map bare
        return s!"{← rustType ctor.induct} \{ {", ".intercalate ((fields.zip values).map fun (field, value) => if field == value then field else s!"{field}: {value}")} }"
      if args.size == ctor.numParams + ctor.numFields && !isStructure (← getEnv) ctor.induct then
        let values := (← (args.extract ctor.numParams args.size).toList.mapM tr).map bare
        return s!"{← rustType ctor.induct}::{variant fn}" ++
          (if values.isEmpty then "" else s!"({", ".intercalate values})")
    throwError "Translate: {e} has no Rust form; translate {fn} with emit_fn or state the rule without it"

/-- A Rust expression usable where a value is read: the value itself when it is `Copy`, otherwise
a reference to it. -/
partial def place (e : Expr) : M String := do
  let e := e.consumeMData.headBeta
  if (← typeOf e).copy then return ← tr e
  if e.isFVar then
    if let some (_, name, _) := (← get).vars.find? (·.1 == e.fvarId!) then return name
  if let some read ← projection e then return s!"(&{read})"
  return s!"(&{← tr e})"

/-- The field read `e` stands for, if it projects a structure or a pair. -/
partial def projection (e : Expr) : M (Option String) := do
  let .const fn _ := e.getAppFn | return none
  let some info ← getProjectionFnInfo? fn | return none
  unless e.getAppNumArgs == info.numParams + 1 do return none
  let struct := info.ctorName.getPrefix
  let fields := getStructureFields (← getEnv) struct
  let name := if struct == ``Prod then toString info.i else snake fields[info.i]!.getString!
  return some s!"{← place e.appArg!}.{name}"

partial def equal (a b : Expr) : M String := do
  if (← typeOf a).copy then return s!"({← tr a} == {← tr b})"
  return s!"(*{← place a} == *{← place b})"

/-- The closure pattern and body for `f` applied to one item. -/
partial def under (f : Expr) (passing : Passing) : M (String × String) := do
  let .forallE binder domain _ _ ← whnf (← inferType f) | throwError "Translate: {f} is not a function"
  let binder := if let .lam name .. := f then name else binder
  let copy := (← toTy domain).copy
  withLocalDeclD binder domain fun item => do
    let name ← bind item (if copy then .owned else .ref)
    let body ← tr (f.beta #[item])
    let pattern := match passing, copy with
      | .value, _ => name
      | .ref, true => "&" ++ name
      | .ref, false => name
      | .refRef, true => "&&" ++ name
      | .refRef, false => "&" ++ name
    return (pattern, body)

partial def iterate (items f : Expr) (passing : Passing) (method finish : String) : M String := do
  let (pattern, body) ← under f passing
  return s!"{← place items}.iter().{method}(|{pattern}| {body}){finish}"

/-- A method on an option that is `Copy`. -/
partial def optional (option f : Expr) (passing : Passing) (method : String) : M String := do
  unless (← typeOf option).copy do throwError "Translate: {method} on {option} has no Rust form"
  let (pattern, body) ← under f passing
  return s!"{← tr option}.{method}(|{pattern}| {body})"

/-- A Rust condition for a decidable proposition. Any instance decides it, so none is checked. -/
partial def prop (p : Expr) : M String := do
  let p := p.consumeMData.headBeta
  let two (op : String) (type inst a b : Expr) : M String := do
    numeric type inst
    return s!"({← tr a} {op} {← tr b})"
  match p.getAppFn.constName?, p.getAppArgs with
  | some ``Eq, #[_, a, .const ``Bool.true _] => tr a
  | some ``Eq, #[_, a, b] => equal a b
  | some ``Ne, #[_, a, b] => return s!"!{← equal a b}"
  | some ``LT.lt, #[type, inst, a, b] => two "<" type inst a b
  | some ``LE.le, #[type, inst, a, b] => two "<=" type inst a b
  | some ``GE.ge, #[type, inst, a, b] => two ">=" type inst a b
  | _, _ => throwError "Translate: the condition {p} has no Rust form"

/-- A Rust pattern for a Lean pattern; a variable the arm does not read becomes `_`. -/
partial def pattern (p body : Expr) (byValue : Bool) : M String := do
  let p := p.consumeMData
  if p.isFVar then
    if !(body.containsFVar p.fvarId!) then return "_"
    let copy := (← typeOf p).copy
    return ← bind p (if byValue then .owned else if copy then .refCopy else .ref)
  let .const fn _ := p.getAppFn | throwError "Translate: the pattern {p} has no Rust form"
  let args := p.getAppArgs
  match fn, args with
  | ``Bool.true, _ => return "true"
  | ``Bool.false, _ => return "false"
  | ``Option.none, _ => return "None"
  | ``Option.some, #[_, a] => return s!"Some({← pattern a body byValue})"
  | ``Prod.mk, #[_, _, a, b] => return s!"({← pattern a body byValue}, {← pattern b body byValue})"
  | ``List.nil, _ => return "[]"
  | ``List.cons, #[_, head, rest] =>
    unless rest.isFVar do throwError "Translate: the pattern {p} has no Rust form"
    let rest ← if body.containsFVar rest.fvarId! then pure ((← bind rest .ref) ++ " @ ..") else pure ".."
    return s!"[{← pattern head body byValue}, {rest}]"
  | _, _ =>
    let env ← getEnv
    let some (.ctorInfo ctor) := env.find? fn | throwError "Translate: the pattern {p} has no Rust form"
    if isStructure env ctor.induct then throwError "Translate: the pattern {p} has no Rust form"
    let parts ← (args.extract ctor.numParams args.size).toList.mapM (pattern · body byValue)
    return s!"{← rustType ctor.induct}::{variant fn}" ++ (if parts.isEmpty then "" else s!"({", ".intercalate parts})")

/-- Rust for `e` where a block may stand: a function body, a branch, or a match arm. -/
partial def tail (e : Expr) : M String := do
  let e := e.consumeMData.headBeta
  if let (``ite, #[_, condition, _, yes, no]) := e.getAppFnArgs then
    let other ← tail no
    let other := if other.startsWith "if " then " " ++ other else " {\n" ++ other ++ "\n}"
    return s!"if {bare (← prop condition)} \{\n{← tail yes}\n} else{other}"
  let some app ← matchMatcherApp? e | return bare (← tr e)
  unless app.remaining.isEmpty do throwError "Translate: {e} applies the result of a match"
  let byValue ← app.discrs.mapM fun discr => do return (← typeOf discr).copy
  let discrs ← app.discrs.toList.mapM fun discr => do
    if let .list _ ← typeOf discr then return s!"&{← place discr}[..]" else place discr
  let tuple (parts : List String) := if parts.length == 1 then parts.head! else s!"({", ".intercalate parts})"
  let matcher := mkAppN (mkConst app.matcherName app.matcherLevels.toList) app.params
  let arms ← withLocalDeclD `motive (← inferType app.motive) fun motive => do
    let type ← inferType (mkAppN matcher (#[motive] ++ app.discrs))
    forallBoundedTelescope type app.alts.size fun alts _ => do
      (alts.zip app.alts).toList.mapM fun (alt, body) => do
        forallTelescope (← inferType alt) fun fields target => do
          let body := body.beta fields
          let parts ← (target.getAppArgs.zip byValue).toList.mapM fun (p, value) => pattern p body value
          let arm ← tail body
          return if arm.contains '\n' then s!"{tuple parts} => \{\n{arm}\n}" else s!"{tuple parts} => {arm},"
  return s!"match {tuple discrs} \{\n{"\n".intercalate arms}\n}"

end

end Translate
