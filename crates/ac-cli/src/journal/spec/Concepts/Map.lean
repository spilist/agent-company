import Concepts

/-! Checks the declared concepts and renders the concept map and its Rust references. -/

namespace AcConcepts

open AcJournal

/-- What the map shows for a citation, and how far it is checked. Only a Lean name is resolved by the
compiler, and even then it need not state the claim. -/
def Evidence.shown : Evidence → String × String
  | .lean n => ("Lean `" ++ n.toString ++ "`", "Lean name resolves")
  | .code p => ("Code [" ++ p ++ "](<../" ++ p ++ ">)", "cited, unchecked")
  | .design p => ("Design [" ++ p ++ "](<../" ++ p ++ ">)", "cited, unchecked")
  | .unverified => ("Intended, not verified", "intended, unverified")

/-- Whether the concept cites any Lean name, which the map shades. -/
def Concept.leanNamed (c : Concept) : Bool :=
  c.evidence.any fun | .lean _ => true | _ => false

/-- A reference `concept.action` names a declared concept and one of its actions. -/
def resolves (ref : String) : Bool :=
  match ref.splitOn "." with
  | [c, a] => concepts.any fun k => k.id == c && k.actions.any fun p => p.name.toLower == a
  | _ => false

#guard syncs.all fun s => resolves s.source && resolves s.target
def needsOf (id : String) : List String := (concepts.filter (·.id == id)).flatMap (·.needs.map (·.name))

/-- Everything reached from `ids` by needs, in at most `steps` steps. -/
def within : Nat → List String → List String
  | 0, ids => ids
  | n + 1, ids => within n (ids ++ ids.flatMap needsOf).eraseDups

/-- All a concept needs, directly or through another concept; it includes the concept itself only on a cycle. -/
def reachOf (id : String) : List String := within concepts.length (needsOf id)

-- Ids are unique, and needs name declared concepts, form no cycle and repeat nothing stated or implied.
#guard (concepts.map (·.id)).eraseDups.length == concepts.length
#guard concepts.all fun c => c.needs.all fun n => !n.says.isEmpty && concepts.any (·.id == n.name)
#guard concepts.all fun c => !(reachOf c.id).contains c.id
#guard concepts.all fun c => (needsOf c.id).eraseDups.length == c.needs.length &&
  c.needs.all fun n => !c.needs.any fun m => (reachOf m.name).contains n.name

/-- The smallest set that carries work to a judged end: Verdict, chosen by hand, and all it needs. -/
def smallest : List Concept := concepts.filter fun c => c.id == "verdict" || (reachOf "verdict").contains c.id

#guard concepts.all fun c => !c.state.isEmpty && !c.actions.isEmpty && !c.purpose.isEmpty && !c.principle.isEmpty

def node (ref : String) : String := (ref.splitOn ".").headD ref

/-- One indented line of a diagram. -/
def drawn (lines : List String) : String := String.join (lines.map ("    " ++ · ++ "\n"))

def bullets (items : List String) : String := String.join (items.map ("- " ++ · ++ "\n"))

def mermaid : String :=
  "flowchart TD\n" ++ drawn (
    (concepts.map fun c => c.id ++ "[\"" ++ c.name ++ "\"]:::" ++ (if c.leanNamed then "named" else "prose")) ++
    (syncs.map fun s => node s.source ++ " -->|\"" ++ s.id ++ "\"| " ++ node s.target) ++
    ["classDef named fill:#d8f0dc,stroke:#2f7d3f", "classDef prose fill:#eeeeee,stroke:#777777"])

def named (ids : List String) : String := listed ((concepts.filter (ids.contains ·.id)).map (·.name))

/-- An arrow points at what is needed. To stay clear on a phone, a concept with no arrow is declared last. -/
def needsMermaid : String :=
  let alone (c : Concept) := c.needs.isEmpty && !concepts.any (·.needs.any (·.name == c.id))
  let draw (c : Concept) := let label := "[\"" ++ c.name.replace " " "<br/>" ++ "\"]"
    c.id ++ (if c.needs.isEmpty then "(" ++ label ++ ")" else label)
  "%%{init: {\"flowchart\": {\"rankSpacing\": 50}}}%%\nflowchart TD\n" ++ drawn (
    (concepts.reverse.filter (!alone ·)).map draw ++
    (concepts.flatMap fun c => (needsOf c.id).map (c.id ++ " --> " ++ ·)) ++ (concepts.filter alone).map draw ++
    ["classDef smallest fill:#d8e6f7,stroke:#2f5d8d,stroke-width:3px", "class " ++ String.intercalate "," (smallest.map (·.id)) ++ " smallest"])

def needsText : String :=
  "An arrow points from a concept to one it cannot do without in this product, after the dependency diagram in Daniel Jackson’s *The Essence of Software*.\n" ++
  "Rounded concepts need no other: " ++ named ((concepts.filter (·.needs.isEmpty)).map (·.id)) ++ ". That does not make them enough alone; a mission closes only once it has work.\n" ++
  "Thick blue concepts are the smallest set that carries work to a judged end: " ++ named (smallest.map (·.id)) ++ ".\n" ++
  "People judged the needs, their reasons and the choice of Verdict. Lean checks their form: names exist, no need is circular and none is repeated or already implied.\n\n" ++
  "```mermaid\n" ++ needsMermaid ++ "```\n\n" ++
  "The synchronization map below answers a different question: what follows or is constrained when an action happens.\n" ++
  "Two concepts can move together without a need: a retry after a lost reply synchronizes Correction across channels with Request replay, yet neither needs the other.\n" ++
  "A need can also have no synchronization, as Session needs Conversation.\n\n" ++
  bullets (concepts.map fun c =>
    let direct := needsOf c.id
    let rest := (reachOf c.id).filter (!direct.contains ·)
    c.name ++ (if direct.isEmpty then " needs no other concept." else " needs " ++ named direct ++
      (if rest.isEmpty then "" else " (indirectly " ++ named rest ++ ")") ++ ". " ++ String.intercalate " " (c.needs.map (·.says)))) ++ "\n"

/-- Rules open to this many phases or more are listed under the diagram instead of drawn. -/
def broad : Nat := 4

/-- The phase changes the journal allows, read from its rules rather than retyped. -/
def phaseMermaid : String :=
  "stateDiagram-v2\n    [*] --> ready\n" ++
  drawn ((rules.filter (·.phases.length < broad)).flatMap fun r =>
    r.phases.map fun p => p.name.toLower ++ " --> " ++ r.into.name.toLower ++ " : " ++ r.action.name.toLower)

/-- The broad rules, said in words so the diagram stays readable. -/
def broadText : String :=
  bullets ((rules.filter (·.phases.length ≥ broad)).map fun r =>
    r.action.name ++ " moves a task from " ++ phaseNames r.phases ++ " to " ++ r.into.name.toLower ++ ".")

def parts (items : List Part) : String := bullets (items.map fun p => p.name ++ ": " ++ p.says)

def conceptText (c : Concept) : String :=
  "## " ++ c.name ++ "\n\n" ++
  "Purpose: " ++ c.purpose ++ "\n" ++
  "Code names: " ++ c.alias ++ ".\n" ++
  (match c.vocabulary with
    | some v => "Vocabulary entry: `" ++ v ++ "` in the [company vocabulary](<Company Vocabulary.yaml>).\n"
    | none => "Vocabulary entry: none yet.\n") ++
  (if c.leanNamed then "Status: cites Lean names that resolve.\n" else "Status: described; cites no Lean definition.\n") ++
  "\n### State\n\n" ++ parts c.state ++
  "\n### Actions\n\n" ++ parts c.actions ++
  "\n### Operational principle\n\n" ++ c.principle ++ "\n" ++
  "\n### Evidence\n\n" ++ bullets (c.evidence.map (·.shown.1)) ++ "\n"

def syncText (s : Sync) : String :=
  "| " ++ s.id ++ " | " ++ s.source ++ " | " ++ s.target ++ " | " ++ s.why ++ " | " ++ s.evidence.shown.1 ++ " | " ++ s.evidence.shown.2 ++ " |\n"

def mapSource : String :=
  "The concept map shows what the company's core concepts are, what each one owns, which ones it needs and how they act on each other.\n" ++
  "It is generated from [Concepts.lean](../crates/ac-cli/src/journal/spec/Concepts.lean), so edit that file and run `cargo xtask generate`; a hand edit fails the generated-file check.\n" ++
  "In the synchronization map, green concepts cite Lean definitions whose names the compiler resolves, which shows the names exist and does not prove the described behavior; grey concepts cite no Lean definition.\n" ++
  "An arrow there is a synchronization: when its source action happens, its target is constrained or follows.\n" ++
  "The last column of the synchronization table says how far each arrow is checked.\n\n" ++
  "Computed from Lean: the task phases, actions and transitions, which come from Contract.lean, the mission closure examples and terminal phases from Board/Work.lean, the area lookup examples from Board.lean, the Cron wake conditions with its route and resume phases from Worker/Observation.lean, the receipt examples from Delivery.lean, the receiver examples from Delivery/Hold.lean, the smallest set and indirect needs, and the list of cited names.\n" ++
  "Written by hand: the needs and their reasons, how the wake observes processes, locks and routes, the remaining principle text, purposes and synchronization sentences, and the remaining state and action descriptions, which are not checked against code.\n" ++
  "Not covered yet: the product apps, and vocabulary entries for " ++
    named ((concepts.filter (·.vocabulary.isNone)).map (·.id)) ++ ".\n\n" ++
  "## Dependencies\n\n" ++ needsText ++
  "## Map\n\n```mermaid\n" ++ mermaid ++ "```\n\n" ++
  "## Task phases\n\nThe transitions are read from [Contract.lean](../crates/ac-cli/src/journal/spec/Contract.lean), not retyped.\n\n```mermaid\n" ++ phaseMermaid ++ "```\n\n" ++
  "Rules open from many phases are not drawn:\n\n" ++ broadText ++ "\n" ++
  "## Synchronizations\n\n| Name | When | Then | Meaning | Evidence | Status |\n|---|---|---|---|---|---|\n" ++
  String.join (syncs.map syncText) ++ "\n" ++
  String.join (concepts.map conceptText)

def files : List (String × String) :=
  (concepts.flatMap (fun c => c.evidence.map (c.id, ·)) ++ syncs.map fun s => (s.id, s.evidence)).filterMap
    fun (id, evidence) => match evidence with
      | .code p | .design p => some (id, p)
      | .lean _ | .unverified => none

def rustPairs (name : String) (pairs : List (String × String)) : String :=
  "#[rustfmt::skip]\npub const " ++ name ++ ": &[(&str, &str)] = &[" ++
  String.intercalate ", " (pairs.map fun (k, v) => "(\"" ++ k ++ "\", \"" ++ v ++ "\")") ++ "];\n"

def conceptsRust : String :=
  "// Generated from journal/spec/Concepts.lean.\n" ++
  rustPairs "VOCABULARY" (concepts.filterMap fun c => c.vocabulary.map (c.id, ·)) ++ rustPairs "FILES" files

end AcConcepts
