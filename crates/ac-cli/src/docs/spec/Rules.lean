import Contract

namespace AcDocs

open Lean

def decisionOnly : List (Path × String) := [(["kind"], "decision")]

def acceptedSources : Rule :=
  ⟨"decision.accepted-sources", ["sources"], .texts 1,
    decisionOnly ++ [(["decision", "status"], "accepted")]⟩

def rules : List Rule := [
  ⟨"doc.schema", ["schema"], .choice ["ac.document/v1"], []⟩,
  ⟨"doc.id", ["id"], .text, []⟩,
  ⟨"doc.kind", ["kind"], .choice ["decision", "guide", "principle", "plan", "reference"], []⟩,
  ⟨"doc.title", ["title"], .text, []⟩,
  ⟨"doc.revision", ["revision"], .natural 1 18446744073709551615, []⟩,
  ⟨"doc.sources", ["sources"], .texts 0, []⟩,
  ⟨"decision.status", ["decision", "status"],
    .choice ["proposed", "accepted", "rejected", "superseded"], decisionOnly⟩,
  ⟨"decision.date", ["decision", "decided_on"], .text,
    decisionOnly ++ [(["decision", "status"], "accepted")]⟩,
  ⟨"decision.supersedes", ["decision", "supersedes"], .texts 0, decisionOnly⟩,
  acceptedSources
]

theorem accepted_decision_has_sources (doc : Json)
    (accepted : accepts rules doc = true)
    (kind : (read doc ["kind"]).getStr?.toOption = some "decision")
    (status : (read doc ["decision", "status"]).getStr?.toOption = some "accepted") :
    (Shape.texts 1).holds (read doc ["sources"]) = true := by
  have checked := (accepts_iff rules doc).1 accepted acceptedSources (by simp [rules])
  simpa [Rule.holds, Rule.active, acceptedSources, decisionOnly, kind, status] using checked

end AcDocs
