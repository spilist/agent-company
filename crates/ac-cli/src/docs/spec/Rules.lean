import Contract

namespace AcDocs

open Lean

def acceptedOnly : List (Path × String) := [(["status"], "accepted")]

def acceptedSources : Rule :=
  ⟨"adr.accepted-sources", ["sources"], .texts 1, acceptedOnly,
    "Link the discussion or evidence supporting this accepted decision."⟩

def rules : List Rule := [
  ⟨"adr.status", ["status"], .choice ["proposed", "accepted", "rejected", "superseded"], [],
    "Choose the decision's actual review state."⟩,
  ⟨"adr.sources", ["sources"], .texts 0, [],
    "Write source references as YAML list items."⟩,
  ⟨"adr.date", ["decided_on"], .text, acceptedOnly,
    "Record the decision date as a quoted string."⟩,
  acceptedSources
]

theorem accepted_decision_has_sources (doc : Json)
    (accepted : accepts rules doc = true)
    (status : (read doc ["status"]).getStr?.toOption = some "accepted") :
    (Shape.texts 1).holds (read doc ["sources"]) = true := by
  have checked := (accepts_iff rules doc).1 accepted acceptedSources (by simp [rules])
  simpa [Rule.holds, Rule.active, acceptedSources, acceptedOnly, status] using checked

end AcDocs
