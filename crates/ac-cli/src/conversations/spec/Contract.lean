namespace AcConversations

inductive Disposition where
  | insert
  | replay
  | conflict
  deriving Repr, DecidableEq

def classify (present identical : Bool) : Disposition :=
  if present then
    if identical then .replay else .conflict
  else .insert

def receive (existing : Option String) (incoming : String) : Except Unit String :=
  match classify existing.isSome (existing == some incoming) with
  | .insert | .replay => .ok incoming
  | .conflict => .error ()

theorem accepts_new (incoming : String) :
    receive none incoming = .ok incoming := by
  simp [receive, classify]

theorem replay_is_idempotent (incoming : String) :
    receive (some incoming) incoming = .ok incoming := by
  simp [receive, classify]

theorem rejects_rewrite (existing incoming : String) (different : existing ≠ incoming) :
    receive (some existing) incoming = .error () := by
  simp [receive, classify, different]

theorem preserves_existing (existing incoming value : String)
    (accepted : receive (some existing) incoming = .ok value) : value = existing := by
  by_cases same : existing = incoming
  · subst incoming
    simpa [receive, classify] using accepted.symm
  · simp [receive, classify, same] at accepted

inductive SourceCheck where
  | length
  | prefix

def SourceCheck.holds (check : SourceCheck) (previous incoming : List UInt8) : Bool :=
  match check with
  | .length => previous.length ≤ incoming.length
  | .prefix => incoming.take previous.length == previous

def sourceChecks : List SourceCheck := [.length, .prefix]

def sourceContinues (previous incoming : List UInt8) : Bool :=
  sourceChecks.all fun check => check.holds previous incoming

theorem continued_source_preserves_prefix (previous incoming : List UInt8)
    (accepted : sourceContinues previous incoming = true) :
    incoming.take previous.length = previous := by
  have conditions : previous.length ≤ incoming.length ∧ incoming.take previous.length = previous := by
    simpa [sourceContinues, sourceChecks, SourceCheck.holds] using accepted
  exact conditions.2

theorem continued_source_cannot_shrink (previous incoming : List UInt8)
    (accepted : sourceContinues previous incoming = true) :
    previous.length ≤ incoming.length := by
  have conditions : previous.length ≤ incoming.length ∧ incoming.take previous.length = previous := by
    simpa [sourceContinues, sourceChecks, SourceCheck.holds] using accepted
  exact conditions.1

theorem complete_append_is_accepted (previous extra : List UInt8) :
    sourceContinues previous (previous ++ extra) = true := by
  simp [sourceContinues, sourceChecks, SourceCheck.holds]

def SourceCheck.rust : SourceCheck → String
  | .length => "previous.len() <= incoming.len()"
  | .prefix => "incoming.get(..previous.len()) == Some(previous)"

def Disposition.rust : Disposition → String
  | .insert => "Insert"
  | .replay => "Replay"
  | .conflict => "Conflict"

def cases : List (Bool × Bool) := [(false, false), (false, true), (true, false), (true, true)]

def rustSource : String :=
  "#[derive(Debug, PartialEq, Eq)]\npub enum Disposition {\n    Insert,\n    Replay,\n    Conflict,\n}\n\n" ++
  "pub fn classify(present: bool, identical: bool) -> Disposition {\n    match (present, identical) {\n" ++
  String.join (cases.map fun (present, identical) =>
    s!"        ({present}, {identical}) => Disposition::{(classify present identical).rust},\n") ++
  "    }\n}\n\n" ++
  "pub fn source_continues(previous: &[u8], incoming: &[u8]) -> bool {\n" ++
  "    " ++ String.intercalate " && " (sourceChecks.map SourceCheck.rust) ++ "\n}\n"

end AcConversations
