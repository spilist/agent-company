import Lean

namespace AcPublication

inductive File where
  | missing | matching | different
  deriving Repr, DecidableEq, BEq

inductive Decision where
  | write | adopt | conflict | superseded
  deriving Repr, DecidableEq, BEq

def decide (current previous : Bool) (file : File) : Decision :=
  if current && previous then
    match file with
    | .missing => .write
    | .matching => .adopt
    | .different => .conflict
  else .superseded

theorem adoption_requires_current_basis_and_exact_file (current previous : Bool) (file : File)
    (h : decide current previous file = .adopt) :
    current = true ∧ previous = true ∧ file = .matching := by
  cases current <;> cases previous <;> cases file <;> simp_all [decide]

theorem a_conflicting_file_is_never_replaced (current previous : Bool) :
    decide current previous .different ≠ .write := by
  cases current <;> cases previous <;> simp [decide]

theorem stale_work_is_not_adopted (previous : Bool) (file : File) :
    decide false previous file = .superseded := by simp [decide]

theorem a_lost_receipt_recovers_without_another_write :
    decide true true .matching = .adopt := by rfl

def files : List File := [.missing, .matching, .different]
def File.name : File → String
  | .missing => "Missing" | .matching => "Matching" | .different => "Different"
def Decision.name : Decision → String
  | .write => "Write" | .adopt => "Adopt" | .conflict => "Conflict" | .superseded => "Superseded"
def decisions : List Decision := [.write, .adopt, .conflict, .superseded]

def rustEnum (name : String) (variants : List String) : String :=
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum " ++ name ++ " {\n" ++
  String.join (variants.map fun name => "    " ++ name ++ ",\n") ++ "}\n\n"

def readable : String :=
  "Publication recovery checks the current accepted task and previous adoption before inspecting the planned file.\n\n" ++
  "| Current task | Same previous adoption | File | Decision |\n|---|---|---|---|\n" ++
  String.join ([false, true].flatMap fun current => [false, true].flatMap fun previous => files.map fun file =>
    s!"| {current} | {previous} | {file.name} | {(decide current previous file).name} |\n")

def rustSource : String :=
  "// Generated from journal/spec/Publication.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++
  rustEnum "File" (files.map File.name) ++ rustEnum "Decision" (decisions.map Decision.name) ++
  "#[rustfmt::skip]\npub fn decide(current: bool, previous: bool, file: File) -> Decision {\n    match (current, previous, file) {\n" ++
  String.join ([false, true].flatMap fun current => [false, true].flatMap fun previous => files.map fun file =>
    s!"        ({current}, {previous}, File.{file.name}) => Decision.{(decide current previous file).name},\n" |>.replace "File." "File::" |>.replace "Decision." "Decision::") ++
  "    }\n}\n"

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"
def tlaSource : String :=
  "---- MODULE PublicationRules ----\n" ++
  "Decide(current, previous, file) == CASE\n" ++
  String.intercalate "\n  [] " ([false, true].flatMap fun current => [false, true].flatMap fun previous => files.map fun file =>
    "    current = " ++ tlaBool current ++ " /\\ previous = " ++ tlaBool previous ++ " /\\ file = \"" ++ file.name.toLower ++ "\" -> \"" ++ (decide current previous file).name.toLower ++ "\"") ++ "\n====\n"

end AcPublication
