import Lean

namespace AcPublication

inductive File where
  | missing | matching | different
  deriving Repr, DecidableEq, BEq

inductive Decision where
  | write | adopt | conflict | superseded
  deriving Repr, DecidableEq, BEq

def decide (current previous covered authorized reviewed : Bool) (file : File) : Decision :=
  if current && previous && covered && authorized && reviewed then
    match file with
    | .missing => .write
    | .matching => .adopt
    | .different => .conflict
  else .superseded

theorem adoption_requires_current_covered_authorized_reviewed_basis_and_exact_file
    (current previous covered authorized reviewed : Bool) (file : File)
    (h : decide current previous covered authorized reviewed file = .adopt) :
    current = true ∧ previous = true ∧ covered = true ∧ authorized = true ∧ reviewed = true ∧ file = .matching := by
  cases current <;> cases previous <;> cases covered <;> cases authorized <;> cases reviewed <;> cases file <;> simp_all [decide]

theorem a_conflicting_file_is_never_replaced (current previous covered authorized reviewed : Bool) :
    decide current previous covered authorized reviewed .different ≠ .write := by
  cases current <;> cases previous <;> cases covered <;> cases authorized <;> cases reviewed <;> simp [decide]

theorem stale_work_is_not_adopted (previous covered authorized reviewed : Bool) (file : File) :
    decide false previous covered authorized reviewed file = .superseded := by simp [decide]

theorem unknown_or_stale_coverage_is_not_adopted (current previous authorized reviewed : Bool) (file : File) :
    decide current previous false authorized reviewed file = .superseded := by simp [decide]

theorem revoked_authority_is_not_adopted (current previous covered reviewed : Bool) (file : File) :
    decide current previous covered false reviewed file = .superseded := by simp [decide]

theorem missing_required_review_is_not_adopted (current previous covered authorized : Bool) (file : File) :
    decide current previous covered authorized false file = .superseded := by simp [decide]

theorem a_lost_receipt_recovers_without_another_write :
    decide true true true true true .matching = .adopt := by rfl

def files : List File := [.missing, .matching, .different]
def File.name : File → String
  | .missing => "Missing" | .matching => "Matching" | .different => "Different"
def Decision.name : Decision → String
  | .write => "Write" | .adopt => "Adopt" | .conflict => "Conflict" | .superseded => "Superseded"
def decisions : List Decision := [.write, .adopt, .conflict, .superseded]

def rustEnum (name : String) (variants : List String) : String :=
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum " ++ name ++ " {\n" ++
  String.join (variants.map fun name => "    " ++ name ++ ",\n") ++ "}\n\n"

def combinations : List (Bool × Bool × Bool × Bool × Bool × File) :=
  [false,true].flatMap fun c => [false,true].flatMap fun p => [false,true].flatMap fun m =>
  [false,true].flatMap fun a => [false,true].flatMap fun r => files.map fun f => (c,p,m,a,r,f)

def readable : String :=
  "Publication recovery rechecks the current target/task, previous adoption, exact conversation coverage, original authority and required independent review before writing or adopting the planned file. Missing facts, including legacy unknown coverage, cannot authorize adoption. A completed historical receipt is not a new pending effect.\n\n" ++
  "| Current basis | Same previous | Coverage current | Authority valid | Review ready | File | Decision |\n|---|---|---|---|---|---|---|\n" ++
  String.join (combinations.map fun (c,p,m,a,r,f) => s!"| {c} | {p} | {m} | {a} | {r} | {f.name} | {(decide c p m a r f).name} |\n")

def rustSource : String :=
  "// Generated from journal/spec/Publication.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++
  rustEnum "File" (files.map File.name) ++ rustEnum "Decision" (decisions.map Decision.name) ++
  "#[rustfmt::skip]\npub fn decide(current: bool, previous: bool, covered: bool, authorized: bool, reviewed: bool, file: File) -> Decision {\n    match (current, previous, covered, authorized, reviewed, file) {\n" ++
  String.join (combinations.map fun (c,p,m,a,r,f) =>
    s!"        ({c}, {p}, {m}, {a}, {r}, File::{f.name}) => Decision::{(decide c p m a r f).name},\n") ++ "    }\n}\n"

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"
def tlaSource : String :=
  "---- MODULE PublicationRules ----\n" ++
  "Decide(current, previous, covered, authorized, reviewed, file) == CASE\n" ++
  String.intercalate "\n  [] " (combinations.map fun (c,p,m,a,r,f) =>
    "    current = " ++ tlaBool c ++ " /\\ previous = " ++ tlaBool p ++ " /\\ covered = " ++ tlaBool m ++
    " /\\ authorized = " ++ tlaBool a ++ " /\\ reviewed = " ++ tlaBool r ++ " /\\ file = \"" ++ f.name.toLower ++ "\" -> \"" ++ (decide c p m a r f).name.toLower ++ "\"") ++ "\n====\n"

end AcPublication
