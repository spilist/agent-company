namespace AcCompany

structure Edge where
  source : String
  target : String
  label : String
  deriving DecidableEq, BEq

def visible (selected : List String) (source target : String) : Bool :=
  selected.contains source && selected.contains target

def project (selected : List String) (edges : List Edge) : List Edge :=
  edges.filter fun edge => visible selected edge.source edge.target

theorem projection_preserves_declared_relation (selected : List String) (edges : List Edge)
    (edge : Edge) (shown : edge ∈ project selected edges) : edge ∈ edges := by
  exact (List.mem_filter.mp shown).1

theorem projection_has_both_endpoints (selected : List String) (edges : List Edge)
    (edge : Edge) (shown : edge ∈ project selected edges) :
    edge.source ∈ selected ∧ edge.target ∈ selected := by
  simpa [visible] using (List.mem_filter.mp shown).2

theorem projection_keeps_every_internal_relation (selected : List String) (edges : List Edge)
    (edge : Edge) (declared : edge ∈ edges)
    (source : edge.source ∈ selected) (target : edge.target ∈ selected) :
    edge ∈ project selected edges := by
  simp [project, visible, declared, source, target]

end AcCompany
