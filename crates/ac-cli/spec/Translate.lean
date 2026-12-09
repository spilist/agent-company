import Lean
open Lean Meta Elab Command

/-! Translates Lean definitions to Rust from their elaborated terms, so a rule has one text.
The translator is not proved: every translated definition is compared with its Lean original on
enumerated samples by one test. A construct outside the supported shape fails the Lean build. -/
namespace Translate

/-- The numbers and strings a definition mentions; its samples are drawn around them. -/
structure Pool where
  nats : List Nat
  strs : List String

/-- At most `limit` elements, spread evenly over the list. -/
def spread (limit : Nat) (xs : List α) : List α :=
  if xs.length ≤ limit then xs else
    let items := xs.toArray
    let step := (items.size + limit - 1) / limit
    (List.range limit).filterMap fun i => items[i * step]?

/-- The values a type is sampled at and how one is written for the Rust side. A finite type lists
every value, so its rules are compared exhaustively. -/
class Sample (α : Type) where
  values : Pool → List α
  json : α → Json

instance : Sample Bool := ⟨fun _ => [false, true], toJson⟩
instance : Sample Nat := ⟨(·.nats), toJson⟩
instance : Sample String := ⟨(·.strs), toJson⟩

instance [Sample α] : Sample (Option α) where
  values pool := none :: (Sample.values pool).map some
  json | none => Json.null | some a => Sample.json a

instance [Sample α] : Sample (List α) where
  values pool :=
    let items := spread 6 (Sample.values pool)
    [] :: items.map ([·]) ++ items.flatMap fun a => items.map fun b => [a, b]
  json items := Json.arr (items.map Sample.json).toArray

instance [Sample α] [Sample β] : Sample (α × β) where
  values pool := (Sample.values pool).flatMap fun a => (Sample.values pool).map fun b => (a, b)
  json | (a, b) => Json.arr #[Sample.json a, Sample.json b]

/-- The rows of a function over its samples: each row is the arguments followed by the result. -/
class Cases (φ : Type) where
  rows : Pool → φ → List (List Json)

instance (priority := low) [Sample α] : Cases α := ⟨fun _ result => [[Sample.json result]]⟩
instance [Sample α] [Cases β] : Cases (α → β) where
  rows pool f := (Sample.values pool).flatMap fun a => (Cases.rows pool (f a)).map (Sample.json a :: ·)

/-- One generated Rust module: its source, its test-only reader, and the rows of each rule. -/
structure Module where
  source : String
  tests : String
  cases : Unit → List (String × List (List Json))

def Module.rust (module : Module) : String := module.source ++ module.tests

/-- Rows per rule above which samples are thinned evenly. -/
def rowLimit := 40000

def casesJson (modules : List (String × Module)) : Json :=
  Json.arr (modules.flatMap fun (name, module) => (module.cases ()).map fun (rule, rows) =>
    Json.arr #[Json.str (name ++ "::" ++ rule),
      Json.arr ((spread rowLimit rows).map fun row => Json.arr row.toArray).toArray]).toArray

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

def keywords : List String := ["as", "box", "fn", "final", "in", "loop", "match", "mod", "move",
  "override", "ref", "self", "type", "use", "where", "priv", "try", "yield", "impl", "dyn", "enum", "struct"]

def quote (text : String) : String :=
  "\"" ++ String.join (text.toList.map fun c =>
    if c == '"' then "\\\"" else if c == '\\' then "\\\\" else if c == '\n' then "\\n" else c.toString) ++ "\""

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
  | some ``Option, #[item] => return .opt (← toTy item)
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

def bind (var : Expr) (kind : Kind) : M String := do
  let base := snake ((← var.fvarId!.getUserName).eraseMacroScopes.getString!)
  let base := if keywords.contains base then base ++ "_" else base
  let taken := (← get).vars.map (·.2.1)
  let name := ((List.range 100).map fun i => if i == 0 then base else s!"{base}_{i}").find? (!taken.contains ·)
  let name := name.getD base
  modify fun state => { state with vars := (var.fvarId!, name, kind) :: state.vars }
  return name

def typeOf (e : Expr) : M Ty := do toTy (← inferType e)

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
  if let .lit (.natVal n) := e then return ← nat n
  if let .lit (.strVal s) := e then
    modify fun state => { state with strs := s :: state.strs }
    return quote s ++ ".to_owned()"
  if e.isLet || e.isAppOf ``ite || (← matchMatcherApp? e).isSome then
    return "(" ++ (← tail e) ++ ")"
  if let .proj struct index target := e then return ← field struct index target true
  let args := e.getAppArgs
  if e.getAppFn.isFVar && args.size == 1 then
    let facts ← place e.getAppFn
    if let .const guard _ := args[0]! then return s!"{facts}.{snake guard.getString!}"
    return s!"{facts}.get({← tr args[0]!})"
  let .const fn _ := e.getAppFn | throwError "Translate: {e} has no Rust form"
  let two (op : String) (a b : Expr) : M String := do return s!"({← tr a} {op} {← tr b})"
  match fn, args with
  | ``OfNat.ofNat, #[_, .lit (.natVal n), _] => nat n
  | ``Bool.and, #[a, b] => two "&&" a b
  | ``Bool.or, #[a, b] => two "||" a b
  | ``Bool.not, #[a] => return s!"!{← tr a}"
  | ``Bool.true, #[] => return "true"
  | ``Bool.false, #[] => return "false"
  | ``BEq.beq, #[_, _, a, b] => equal a b
  | ``bne, #[_, _, a, b] => return s!"!{← equal a b}"
  | ``Decidable.decide, #[p, _] => prop p
  | ``HAdd.hAdd, #[_, _, _, _, a, b] => two "+" a b
  | ``HMul.hMul, #[_, _, _, _, a, b] => two "*" a b
  | ``HSub.hSub, #[_, _, _, _, a, b] => return s!"{← tr a}.saturating_sub({← tr b})"
  | ``Min.min, #[_, _, a, b] => return s!"{← tr a}.min({← tr b})"
  | ``Max.max, #[_, _, a, b] => return s!"{← tr a}.max({← tr b})"
  | ``HAppend.hAppend, #[_, _, _, _, a, b] => return s!"[{← tr a}, {← tr b}].concat()"
  | ``Option.some, #[_, a] => return s!"Some({← tr a})"
  | ``Option.none, #[_] => return "None"
  | ``Prod.mk, #[_, _, a, b] => return s!"({← tr a}, {← tr b})"
  | ``List.nil, #[_] => return "Vec::new()"
  | ``List.cons, #[_, head, rest] =>
    let mut items := #[head]
    let mut rest := rest
    while rest.isAppOfArity ``List.cons 3 do
      items := items.push rest.appFn!.appArg!
      rest := rest.appArg!
    let listed := s!"vec![{", ".intercalate (← items.toList.mapM tr)}]"
    if rest.isAppOf ``List.nil then return listed
    return s!"[{listed}, {← tr rest}].concat()"
  | ``List.all, #[_, items, f] => iterate items f .ref "all" ""
  | ``List.any, #[_, items, f] => iterate items f .ref "any" ""
  | ``List.filter, #[_, f, items] => iterate items f .refRef "filter" ".cloned().collect::<Vec<_>>()"
  | ``List.find?, #[_, f, items] => iterate items f .refRef "find" ".cloned()"
  | ``List.map, #[_, _, f, items] => iterate items f .ref "map" ".collect::<Vec<_>>()"
  | ``List.flatMap, #[_, _, f, items] => iterate items f .ref "flat_map" ".collect::<Vec<_>>()"
  | ``List.findSome?, #[_, _, f, items] => iterate items f .ref "find_map" ""
  | ``List.foldl, #[item, result, f, initial, items] =>
    let copies := ((← toTy item).copy, (← toTy result).copy)
    let (pattern, body) ← withLocalDeclD `held result fun heldVar => withLocalDeclD `item item fun itemVar => do
      let held ← bind heldVar (if copies.2 then .owned else .ref)
      let item ← bind itemVar (if copies.1 then .owned else .ref)
      let body ← tr (f.beta #[heldVar, itemVar])
      let body := if copies.2 then body else s!"\{ let {held} = &{held}; {body} }"
      return (s!"{held}, {if copies.1 then "&" else ""}{item}", body)
    return s!"{← place items}.iter().fold({← tr initial}, |{pattern}| {body})"
  | ``List.contains, #[_, _, items, item] | ``List.elem, #[_, _, item, items] => contains items item
  | ``List.isEmpty, #[_, items] => return s!"{← place items}.is_empty()"
  | ``List.length, #[_, items] => return s!"({← place items}.len() as u64)"
  | ``Option.toList, #[_, option] => return s!"{← tr option}.into_iter().collect::<Vec<_>>()"
  | ``Option.isSome, #[_, option] => return s!"{← place option}.is_some()"
  | ``Option.isNone, #[_, option] => return s!"{← place option}.is_none()"
  | ``Option.getD, #[_, option, default] => return s!"{← tr option}.unwrap_or({← tr default})"
  | ``Option.any, #[_, f, option] => optional option f .value "is_some_and" ""
  | ``Option.all, #[_, f, option] => optional option f .value "is_none_or" ""
  | ``Option.map, #[_, _, f, option] => optional option f .value "map" ""
  | ``Option.bind, #[_, _, option, f] => optional option f .value "and_then" ""
  | ``Option.filter, #[_, f, option] => optional option f .ref "filter" ".cloned()"
  | _, _ =>
    let env ← getEnv
    let self := (← get).self.filter (·.1 == fn)
    if let some rust := (self.map (·.2)).orElse fun _ => ((ruleExt.getState env).find? fn).map (·.rust) then
      return s!"{rust}({", ".intercalate (← args.toList.mapM place)})"
    if let some info ← getProjectionFnInfo? fn then
      if args.size == info.numParams + 1 then
        return ← field info.ctorName.getPrefix info.i args[info.numParams]! true
    if let some (.ctorInfo ctor) := env.find? fn then
      if args.size == ctor.numParams + ctor.numFields then
        let values ← (args.extract ctor.numParams args.size).toList.mapM tr
        let type ← rustType ctor.induct
        if isStructure env ctor.induct then
          let fields := (getStructureFields env ctor.induct).toList.map fun field => snake field.getString!
          return s!"{type} \{ {", ".intercalate ((fields.zip values).map fun (f, v) => s!"{f}: {v}")} }"
        return s!"{type}::{variant fn}" ++
          (if values.isEmpty then "" else s!"({", ".intercalate values})")
    throwError "Translate: {e} has no Rust form; translate {fn} with emit_fn or state the rule without it"

partial def nat (n : Nat) : M String := do
  modify fun state => { state with nats := n :: state.nats }
  return toString n

/-- A Rust expression usable where a value is read: the value itself when it is `Copy`, otherwise
a reference to it. -/
partial def place (e : Expr) : M String := do
  let e := e.consumeMData.headBeta
  if (← typeOf e).copy then return ← tr e
  if e.isFVar then
    if let some (_, name, _) := (← get).vars.find? (·.1 == e.fvarId!) then return name
  if let .proj struct index target := e then return ← field struct index target false
  if let .const fn _ := e.getAppFn then
    if let some info ← getProjectionFnInfo? fn then
      if e.getAppNumArgs == info.numParams + 1 then
        return ← field info.ctorName.getPrefix info.i e.appArg! false
  return s!"(&{← tr e})"

partial def field (struct : Name) (index : Nat) (target : Expr) (owned : Bool) : M String := do
  let fields := getStructureFields (← getEnv) struct
  let name := if struct == ``Prod then toString index else snake fields[index]!.getString!
  let read := s!"{← place target}.{name}"
  let copy := (← typeOf (.proj struct index target)).copy
  if copy then return read
  return if owned then read ++ ".to_owned()" else s!"(&{read})"

partial def equal (a b : Expr) : M String := do
  if (← typeOf a).copy then return s!"({← tr a} == {← tr b})"
  return s!"(*{← place a} == *{← place b})"

partial def contains (items item : Expr) : M String := do
  let found ← if (← typeOf item).copy then pure s!"*candidate == {← tr item}"
    else pure s!"*candidate == *{← place item}"
  return s!"{← place items}.iter().any(|candidate| {found})"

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

/-- A method on an option; an option that is not `Copy` is read through references. -/
partial def optional (option f : Expr) (passing : Passing) (method finish : String) : M String := do
  if (← typeOf option).copy then
    let (pattern, body) ← under f (match passing with | .ref => .ref | _ => .value)
    return s!"{← tr option}.{method}(|{pattern}| {body})"
  let (pattern, body) ← under f (match passing with | .ref => .refRef | _ => .ref)
  return s!"{← place option}.as_ref().{method}(|{pattern}| {body}){finish}"

/-- A Rust condition for a decidable proposition. -/
partial def prop (p : Expr) : M String := do
  let p := p.consumeMData.headBeta
  let two (op : String) (a b : Expr) : M String := do return s!"({← tr a} {op} {← tr b})"
  match p.getAppFn.constName?, p.getAppArgs with
  | some ``Eq, #[_, a, .const ``Bool.true _] => tr a
  | some ``Eq, #[_, a, .const ``Bool.false _] => return s!"!{← tr a}"
  | some ``Eq, #[_, a, b] => equal a b
  | some ``Ne, #[_, a, b] => return s!"!{← equal a b}"
  | some ``Not, #[q] => return s!"!{← prop q}"
  | some ``And, #[q, r] => return s!"({← prop q} && {← prop r})"
  | some ``Or, #[q, r] => return s!"({← prop q} || {← prop r})"
  | some ``True, _ => return "true"
  | some ``False, _ => return "false"
  | some ``LT.lt, #[_, _, a, b] => two "<" a b
  | some ``LE.le, #[_, _, a, b] => two "<=" a b
  | some ``GT.gt, #[_, _, a, b] => two ">" a b
  | some ``GE.ge, #[_, _, a, b] => two ">=" a b
  | some ``Membership.mem, #[_, _, _, items, item] => contains items item
  | _, _ => throwError "Translate: the condition {p} has no Rust form"

/-- A Rust pattern for a Lean pattern; a variable the arm does not read becomes `_`. -/
partial def pattern (p body : Expr) (byValue : Bool) : M String := do
  let p := p.consumeMData
  if p.isFVar then
    if !(body.containsFVar p.fvarId!) then return "_"
    let copy := (← typeOf p).copy
    return ← bind p (if byValue then .owned else if copy then .refCopy else .ref)
  if let .lit (.natVal n) := p then return ← nat n
  let .const fn _ := p.getAppFn | throwError "Translate: the pattern {p} has no Rust form"
  let args := p.getAppArgs
  match fn, args with
  | ``OfNat.ofNat, #[_, .lit (.natVal n), _] => nat n
  | ``Bool.true, _ => return "true"
  | ``Bool.false, _ => return "false"
  | ``Option.none, _ => return "None"
  | ``Option.some, #[_, a] => return s!"Some({← pattern a body byValue})"
  | ``Prod.mk, #[_, _, a, b] => return s!"({← pattern a body byValue}, {← pattern b body byValue})"
  | ``List.nil, _ => return "[]"
  | ``List.cons, #[_, head, rest] =>
    let mut parts := [← pattern head body byValue]
    let mut rest := rest.consumeMData
    while rest.isAppOfArity ``List.cons 3 do
      parts := parts ++ [← pattern rest.appFn!.appArg! body byValue]
      rest := rest.appArg!.consumeMData
    if rest.isFVar then
      let name ← if body.containsFVar rest.fvarId! then pure ((← bind rest .ref) ++ " @ ..") else pure ".."
      parts := parts ++ [name]
    else unless rest.isAppOf ``List.nil do throwError "Translate: the pattern {p} has no Rust form"
    return s!"[{", ".intercalate parts}]"
  | _, _ =>
    let env ← getEnv
    let some (.ctorInfo ctor) := env.find? fn | throwError "Translate: the pattern {p} has no Rust form"
    let parts ← (args.extract ctor.numParams args.size).toList.mapM (pattern · body byValue)
    let type ← rustType ctor.induct
    if isStructure env ctor.induct then
      let fields := (getStructureFields env ctor.induct).toList.map fun field => snake field.getString!
      return s!"{type} \{ {", ".intercalate ((fields.zip parts).map fun (f, v) => s!"{f}: {v}")} }"
    return s!"{type}::{variant fn}" ++ (if parts.isEmpty then "" else s!"({", ".intercalate parts})")

/-- Rust for `e` where a block may stand: a function body, a branch, or a match arm. -/
partial def tail (e : Expr) : M String := do
  let e := e.consumeMData.headBeta
  if let .letE name type value body _ := e then
    let copy := (← toTy type).copy
    let value ← tr value
    return ← withLocalDeclD name type fun var => do
      let name ← bind var (if copy then .owned else .ref)
      return s!"let {name} = {if copy then "" else "&"}{value};\n{← tail (body.instantiate1 var)}"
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

def emitFn (declName : Name) : MetaM (Emitted × Rule) := do
  let info ← getConstInfoDefn declName
  let env ← getEnv
  let prefixed := !declName.getPrefix.isAnonymous && (env.find? declName.getPrefix).any (· matches .inductInfo _)
  let rust := (if prefixed then snake declName.getPrefix.getString! ++ "_" else "") ++ snake declName.getString!
  let unfolded ← if ← isRecursiveDefinition declName then getUnfoldEqnFor? declName else pure none
  let over (k : Array Expr → Expr → M (String × String)) : M (String × String) :=
    match unfolded with
    | some equation => do
      forallTelescope (← getConstInfo equation).type fun params statement => do
        let some (_, _, body) := statement.eq? | throwError "Translate: {equation} is not an equation"
        k params body
    | none => lambdaTelescope info.value k
  let run : M (String × String) := over fun params body => do
    let types ← params.mapM typeOf
    let names ← (params.zip types).mapM fun (param, type) => bind param (if type.copy then .owned else .ref)
    let signature := ", ".intercalate ((names.zip types).toList.map fun (name, type) => s!"{name}: {type.param}")
    let result ← typeOf body
    let text := s!"pub fn {rust}({signature}) -> {result.owned} \{\n{← tail body}\n}\n"
    let call := ", ".intercalate (types.toList.zipIdx.map fun (type, i) => reader type s!"args[{i}]")
    return (text, s!"{quote rust} => {rust}({call}).show(),")
  let ((text, arm), state) ← run.run { self := some (declName, rust) }
  let called := (info.value.getUsedConstants.toList.filterMap (ruleExt.getState env).find?)
  let nats := (state.nats ++ called.flatMap (·.nats)).eraseDups
  let strs := (state.strs ++ called.flatMap (·.strs)).eraseDups
  let around := ((([0, 1, 2] ++ nats.flatMap fun n => [n - 1, n, n + 1]).eraseDups).mergeSort (· ≤ ·))
  let pool := s!"\{ nats := {spread 8 around}, strs := {repr (spread 6 (["", "a", "b"] ++ strs).eraseDups)} }"
  let source := (← docs declName) ++ "#[rustfmt::skip]\n#[allow(clippy::all, unused_parens, unused_variables)]\n" ++ indent text
  return ({ source := source, arms := [arm],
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
  let values := " ++ ".intercalate (ctors.map fun (ctor, fields) =>
    (vars fields.length).foldr (fun var inner => s!"((Translate.Sample.values pool).flatMap fun {var} => {inner})")
      s!"[_root_.{ctor} {" ".intercalate (vars fields.length)}]")
  let json := " ".intercalate (ctors.map fun (ctor, fields) =>
    let shown := (vars fields.length).map fun var => s!"Translate.Sample.json {var}"
    let shown := if struct then shown else s!"Lean.Json.str {quote (variant ctor)}" :: shown
    s!"| _root_.{ctor} {" ".intercalate (vars fields.length)} => Lean.Json.arr #[{", ".intercalate shown}]")
  let command := s!"instance : Translate.Sample _root_.{type} where\n  values pool := {values}\n  json {json}"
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
  return { source := header ++ body, tests := ← emitCase type }

/-- The assignments a set of `count` facts is sampled at: every one when they are few, otherwise
those within two facts of all false or all true. -/
def assignments (count : Nat) : List (List Bool) :=
  if count ≤ 8 then
    (List.range (2 ^ count)).map fun bits => (List.range count).map fun i => bits / 2 ^ i % 2 == 1
  else
    [false, true].flatMap fun base =>
      (List.range count).flatMap fun i => (List.range (i + 1)).map fun j =>
        (List.range count).map fun k => if k == i || k == j then !base else base

/-- The Rust struct holding one fact per constructor of an enumeration, for rules that read facts
as a function from it, with the Lean samples of such functions. -/
def emitFacts (guard : Name) : CommandElabM Emitted := do
  let ctors := (← liftTermElabM (constructors guard)).map (·.1)
  let rust ← liftTermElabM (rustType guard)
  let fields := ctors.map fun ctor => snake ctor.getString!
  let index := " ".intercalate (ctors.zipIdx.map fun (ctor, i) => s!"| _root_.{ctor} => {i}")
  let shown := ", ".intercalate (ctors.map fun ctor => s!"Lean.toJson (facts _root_.{ctor})")
  let command := s!"instance : Translate.Sample (_root_.{guard} → Bool) where\n" ++
    s!"  values _ := (Translate.assignments {ctors.length}).map fun bits guard => bits.getD (match guard with {index}) false\n" ++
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
  return { source, tests }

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
             arms := all.arms ++ emitted.arms, cases := all.cases ++ emitted.cases }
  let tests := all.tests ++ "#[cfg(test)]\n#[rustfmt::skip]\n" ++ indent (
    "pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {\n" ++
    "use crate::test_lean::Case;\nSome(match name {\n" ++ "\n".intercalate all.arms ++ "\n_ => return None,\n})\n}")
  let cases ← match Parser.runParserCategory (← getEnv) `term s!"[{", ".intercalate all.cases}]" with
    | .ok parsed => pure (⟨parsed⟩ : TSyntax `term)
    | .error message => throwError "Translate: {message}"
  let source := Syntax.mkStrLit all.source
  let tests := Syntax.mkStrLit tests
  elabCommand (← `(def $module : Translate.Module :=
    { source := $source, tests := $tests, cases := fun _ => $cases }))

end Translate
