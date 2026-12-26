import Relations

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

def commonRules : List Rule := [
  ⟨"document.mapping", [], .object, [], "Use named YAML properties when metadata is present."⟩
] ++ Relations.containerRules

def requiredFrontmatter : Rule :=
  ⟨"adr.frontmatter", [], .object, [],
    "Start an ADR with --- followed by YAML metadata and a closing ---."⟩

structure Profile where
  name : String
  required : Option Rule
  checks : List Rule

def metadataProfile : Profile := ⟨"metadata", none, commonRules⟩
def adrProfile : Profile := ⟨"adr", some requiredFrontmatter, commonRules ++ rules⟩
def profiles : List Profile := [metadataProfile, adrProfile]

def archiveSuffixes : List String := [".tar", ".gz", ".tgz", ".zip", ".xz", ".bz2", ".zst", ".7z"]

def fileBytes : Nat := 102400

def fileRules : List Rule := [
  ⟨"file.archive", ["name"], .suffixFree archiveSuffixes, [],
    "Keep archive bytes in the workspace store's evidence folder and cite the file name and SHA-256."⟩,
  ⟨"file.size", ["bytes"], .atMost fileBytes, [],
    "Keep larger bytes in the workspace store's evidence folder and cite the file name and SHA-256."⟩
]

/-- For a parsed name and byte count, neither a small archive nor an oversized
ordinary file passes. Nested relation checks are independent of this pair. -/
theorem file_rules_exact (doc : Json) (name : String) (size : Nat)
    (hn : (read doc ["name"]).getStr? = .ok name)
    (hs : (read doc ["bytes"]).getNat? = .ok size) :
    accepts fileRules doc = true ↔
      (∀ suffix ∈ archiveSuffixes, name.toLower.endsWith suffix = false) ∧ size ≤ fileBytes := by
  simp [accepts, failures, fileRules, Rule.holds, Rule.active, Shape.holds, hn, hs,
    List.any_eq_false]

def fileProfile : Profile := ⟨"files", none, fileRules⟩
def checkedProfiles : List Profile := profiles ++ [fileProfile]

def Profile.failures (profile : Profile) (metadata : Option Json) : List Rule :=
  match metadata with
  | none => profile.required.toList
  | some doc => AcDocs.failures profile.checks doc ++ Relations.nestedFailures doc

theorem ordinary_markdown_needs_no_metadata :
    metadataProfile.failures none = [] := rfl

theorem adr_requires_metadata :
    adrProfile.failures none = [requiredFrontmatter] := rfl

theorem adr_strengthens_common (metadata : Option Json)
    (accepted : adrProfile.failures metadata = []) :
    metadataProfile.failures metadata = [] := by
  cases metadata with
  | none => rfl
  | some doc =>
    have both : failures (commonRules ++ rules) doc ++ Relations.nestedFailures doc = [] := accepted
    simp only [failures, List.filter_append, List.append_eq_nil_iff] at both
    show failures commonRules doc ++ Relations.nestedFailures doc = []
    simp only [failures, both.1.1, both.2, List.nil_append]

theorem metadata_is_independent_of_adr (doc : Json) :
    metadataProfile.failures (some doc) = failures commonRules doc ++ Relations.nestedFailures doc := rfl

end AcDocs
