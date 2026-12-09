import Contract

namespace AcDocs.Relations

open Lean

inductive Kind where
  | dependsOn | refines | supersedes | supports
  deriving Repr, DecidableEq

def vocabulary : List Kind := [.dependsOn, .refines, .supersedes, .supports]

def Kind.name : Kind → String
  | .dependsOn => "depends_on" | .refines => "refines" | .supersedes => "supersedes" | .supports => "supports"

def Kind.inverse : Kind → String
  | .dependsOn => "required_by" | .refines => "refined_by" | .supersedes => "superseded_by" | .supports => "supported_by"

/-- Support is evidence for one claim, so it neither chains nor forbids a cycle. -/
def Kind.transitive (kind : Kind) : Bool := !(kind == .supports)

def Kind.acyclic (kind : Kind) : Bool := !(kind == .supports)

def Kind.meaning : Kind → String
  | .dependsOn => "The source requires the target within the stated scope."
  | .refines => "The source specializes the target within the stated scope."
  | .supersedes => "The source replaces the target within the stated scope; this declaration does not adopt policy."
  | .supports => "The source provides evidence for the target within the stated scope; support is not transitive."

def policy (kind : String) : Option Kind := vocabulary.find? (·.name == kind)

def transitive (kind : String) : Bool :=
  match policy kind with
  | some known => known.transitive
  | none => false

def acyclic (kind : String) : Bool :=
  match policy kind with
  | some known => known.acyclic
  | none => false

def relationRules : List Rule := [
  ⟨"relation.fields", [], .keys ["kind", "target", "scope", "revision"], [],
    "Declare one typed relation with its target and scope."⟩,
  ⟨"relation.kind", ["kind"], .choice (vocabulary.map (·.name)), [],
    "Use a declared forward relation; inverse relations are derived."⟩,
  ⟨"relation.target", ["target"], .text, [], "Link the target with a relative Markdown link."⟩,
  ⟨"relation.scope", ["scope"], .text, [], "Name the context in which this claim applies."⟩,
  ⟨"relation.revision", ["revision"], .optional .text, [],
    "Retain an explicit target revision when the claim names one."⟩
]

def containerRules : List Rule := [
  ⟨"relation.list", ["relations"], .optional .array, [],
    "Put document relations in YAML list items; absent or null declares none."⟩
]

def nestedFailures (doc : Json) : List Rule :=
  match (read doc ["relations"]).getArr? with
  | .ok items => items.toList.flatMap (AcDocs.failures relationRules)
  | .error _ => []

structure Endpoint where
  path : String
  fragment : Option String
  revision : Option String
  deriving Repr, DecidableEq, FromJson, ToJson

structure Edge where
  source : Endpoint
  target : Endpoint
  kind : String
  scope : String
  deriving Repr, DecidableEq, FromJson, ToJson

def composable (left right : Edge) : Bool :=
  left.target == right.source && left.kind == right.kind && left.scope == right.scope &&
    transitive left.kind

def joined (left right : Edge) : Edge :=
  ⟨left.source, right.target, left.kind, left.scope⟩

def compose (left right : Edge) : Option Edge :=
  if composable left right then some (joined left right) else none

inductive Supported (base : List Edge) : Edge → Prop where
  | declared (edge : Edge) : edge ∈ base → Supported base edge
  | chained (left right : Edge) : Supported base left → Supported base right →
      composable left right = true → Supported base (joined left right)

def unique : List Edge → List Edge
  | [] => []
  | edge :: rest => (unique rest).insert edge

theorem mem_unique (edge : Edge) (edges : List Edge) : edge ∈ unique edges ↔ edge ∈ edges := by
  induction edges with
  | nil => simp [unique]
  | cons first rest ih => simp [unique, ih]

def extend (base known : List Edge) : List Edge :=
  unique (known ++ known.flatMap (fun left => base.filterMap (compose left)))

def close : Nat → List Edge → List Edge → List Edge
  | 0, _, known => known
  | fuel + 1, base, known => close fuel base (extend base known)

def closure (base : List Edge) : List Edge := close base.length base base

def inverse (edge : Edge) : Option Edge :=
  (policy edge.kind).map fun kind => ⟨edge.target, edge.source, kind.inverse, edge.scope⟩

def inferred (base : List Edge) : List Edge :=
  let known := closure base
  known ++ known.filterMap inverse

def forbiddenCycle (edge : Edge) : Bool :=
  edge.source == edge.target && acyclic edge.kind

theorem compose_respects_scope (left right : Edge) (h : composable left right = true) :
    left.scope = right.scope := by
  simp only [composable, Bool.and_eq_true, beq_iff_eq] at h
  exact h.1.2

theorem compose_respects_endpoint (left right : Edge) (h : composable left right = true) :
    left.target = right.source := by
  simp only [composable, Bool.and_eq_true, beq_iff_eq] at h
  exact h.1.1.1

theorem supports_does_not_chain (left right : Edge) (h : left.kind = "supports") :
    composable left right = false := by
  simp [composable, transitive, policy, vocabulary, Kind.name, Kind.transitive, h]

theorem extend_supported (base known : List Edge)
    (sound : ∀ edge ∈ known, Supported base edge) :
    ∀ edge ∈ extend base known, Supported base edge := by
  intro edge member
  simp only [extend, mem_unique, List.mem_append, List.mem_flatMap,
    List.mem_filterMap] at member
  rcases member with retained | ⟨left, leftMem, right, rightMem, result⟩
  · exact sound edge retained
  · unfold compose at result
    split at result
    next allowed =>
      cases Option.some.inj result
      exact Supported.chained left right (sound left leftMem)
        (Supported.declared right rightMem) allowed
    next => contradiction

theorem close_supported (fuel : Nat) (base known : List Edge)
    (sound : ∀ edge ∈ known, Supported base edge) :
    ∀ edge ∈ close fuel base known, Supported base edge := by
  induction fuel generalizing known with
  | zero => exact sound
  | succ fuel ih => exact ih (extend base known) (extend_supported base known sound)

theorem closure_has_declared_support (base : List Edge) :
    ∀ edge ∈ closure base, Supported base edge :=
  close_supported base.length base base (fun edge member => Supported.declared edge member)

theorem close_preserves (fuel : Nat) (base known : List Edge) (edge : Edge)
    (member : edge ∈ known) : edge ∈ close fuel base known := by
  induction fuel generalizing known with
  | zero => exact member
  | succ fuel ih =>
    apply ih (extend base known)
    exact (mem_unique edge _).2 (List.mem_append_left _ member)

theorem declared_edges_survive (base : List Edge) (edge : Edge) (member : edge ∈ base) :
    edge ∈ inferred base :=
  List.mem_append_left _ (close_preserves base.length base base edge member)

theorem inferred_has_explanation (base : List Edge) (edge : Edge) (member : edge ∈ inferred base) :
    Supported base edge ∨ ∃ forward, Supported base forward ∧ inverse forward = some edge := by
  simp only [inferred, List.mem_append, List.mem_filterMap] at member
  rcases member with direct | ⟨forward, present, reversed⟩
  · exact Or.inl (closure_has_declared_support base edge direct)
  · exact Or.inr ⟨forward, closure_has_declared_support base forward present, reversed⟩

end AcDocs.Relations
