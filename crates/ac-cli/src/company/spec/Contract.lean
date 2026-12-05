namespace AcCompany

structure Edge where
  source : String
  target : String
  label : String
  deriving DecidableEq, BEq

inductive Endpoint where
  | source
  | target

def Endpoint.value : Endpoint → Edge → String
  | .source, edge => edge.source
  | .target, edge => edge.target

def endpoints : List Endpoint := [.source, .target]

def visible (selected : List String) (edge : Edge) : Bool :=
  endpoints.all fun endpoint => selected.contains (endpoint.value edge)

def project (selected : List String) (edges : List Edge) : List Edge :=
  edges.filter (visible selected)

theorem projection_preserves_declared_relation (selected : List String) (edges : List Edge)
    (edge : Edge) (shown : edge ∈ project selected edges) : edge ∈ edges := by
  exact (List.mem_filter.mp shown).1

theorem projection_has_both_endpoints (selected : List String) (edges : List Edge)
    (edge : Edge) (shown : edge ∈ project selected edges) :
    edge.source ∈ selected ∧ edge.target ∈ selected := by
  simpa [visible, endpoints, Endpoint.value] using (List.mem_filter.mp shown).2

theorem projection_keeps_every_internal_relation (selected : List String) (edges : List Edge)
    (edge : Edge) (declared : edge ∈ edges)
    (source : edge.source ∈ selected) (target : edge.target ∈ selected) :
    edge ∈ project selected edges := by
  simp [project, visible, endpoints, Endpoint.value, declared, source, target]

def Endpoint.rust : Endpoint → String
  | .source => "selected.iter().any(|id| id == source)"
  | .target => "selected.iter().any(|id| id == target)"

def rustSource : String :=
  "// Generated from company/spec/Contract.lean.\n" ++
  "pub fn visible(selected: &[String], source: &str, target: &str) -> bool {\n    " ++
  String.intercalate " && " (endpoints.map Endpoint.rust) ++ "\n}\n"

end AcCompany
