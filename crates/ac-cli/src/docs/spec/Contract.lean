import Lean

namespace AcDocs

open Lean

abbrev Path := List String

inductive Shape where
  | text
  | choice (values : List String)
  | natural (minimum maximum : Nat)
  | texts (minimum : Nat)
  deriving Repr, DecidableEq

def read (doc : Json) : Path → Json
  | [] => doc
  | key :: rest => read (doc.getObjValD key) rest

def nonemptyText (value : Json) : Bool :=
  match value.getStr? with
  | .ok text => !text.trimAscii.isEmpty
  | .error _ => false

def Shape.holds (shape : Shape) (value : Json) : Bool :=
  match shape with
  | .text => nonemptyText value
  | .choice values =>
    match value.getStr? with
    | .ok valueText => values.contains valueText
    | .error _ => false
  | .natural minimum maximum =>
    match value.getNat? with
    | .ok n => minimum ≤ n && n ≤ maximum
    | .error _ => false
  | .texts minimum =>
    match value.getArr? with
    | .ok values => minimum ≤ values.size && values.all nonemptyText
    | .error _ => false

structure Rule where
  id : String
  path : Path
  shape : Shape
  conditions : List (Path × String) := []
  deriving Repr, DecidableEq

def Rule.active (rule : Rule) (doc : Json) : Bool :=
  rule.conditions.all fun (path, value) => (read doc path).getStr?.toOption == some value

def Rule.holds (rule : Rule) (doc : Json) : Bool :=
  !rule.active doc || rule.shape.holds (read doc rule.path)

def failures (rules : List Rule) (doc : Json) : List Rule :=
  rules.filter fun rule => !rule.holds doc

def accepts (rules : List Rule) (doc : Json) : Bool :=
  (failures rules doc).isEmpty

theorem failure_iff (rules : List Rule) (doc : Json) (rule : Rule) :
    rule ∈ failures rules doc ↔ rule ∈ rules ∧ rule.holds doc = false := by
  simp [failures]

theorem accepts_iff (rules : List Rule) (doc : Json) :
    accepts rules doc = true ↔ ∀ rule ∈ rules, rule.holds doc = true := by
  simp [accepts, failures, List.filter_eq_nil_iff]

theorem strengthening (extra rules : List Rule) (doc : Json) :
    accepts (extra ++ rules) doc = true → accepts rules doc = true := by
  intro accepted
  apply (accepts_iff rules doc).2
  intro rule member
  exact (accepts_iff (extra ++ rules) doc).1 accepted rule (List.mem_append.mpr (Or.inr member))

def Shape.requirement : Shape → String
  | .text => "공백이 아닌 문자열을 기록해야 한다."
  | .choice values => s!"다음 값 중 하나를 기록해야 한다: {String.intercalate ", " values}."
  | .natural minimum maximum => s!"{minimum} 이상 {maximum} 이하의 정수를 기록해야 한다."
  | .texts minimum => s!"공백이 아닌 문자열로 된 목록을 기록해야 한다. 최소 항목 수: {minimum}."

def Rule.message (rule : Rule) : String :=
  s!"{String.intercalate "." rule.path}에는 {rule.shape.requirement}"

end AcDocs
