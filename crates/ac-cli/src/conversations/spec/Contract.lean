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

inductive HeadAction where
  | select
  | replay
  | conflict
  deriving Repr, DecidableEq

def classifyHead (alreadySelected matchesExpected : Bool) : HeadAction :=
  if alreadySelected then .replay
  else if matchesExpected then .select else .conflict

def selectHead (current expected : Option String) (incoming : String) : Except Unit String :=
  match classifyHead (current == some incoming) (current == expected) with
  | .select | .replay => .ok incoming
  | .conflict => .error ()

theorem selection_replay_is_idempotent (expected : Option String) (incoming : String) :
    selectHead (some incoming) expected incoming = .ok incoming := by
  simp [selectHead, classifyHead]

theorem expected_head_allows_selection (current : Option String) (incoming : String) :
    selectHead current current incoming = .ok incoming := by
  by_cases same : current = some incoming <;> simp [selectHead, classifyHead, same]

theorem stale_selection_is_rejected (current expected : Option String) (incoming : String)
    (stale : current ≠ expected) (different : current ≠ some incoming) :
    selectHead current expected incoming = .error () := by
  simp [selectHead, classifyHead, stale, different]

inductive RangeCheck where
  | startsBeforeEnd
  | endsWithinSource

def RangeCheck.holds (check : RangeCheck) (start stop available : Nat) : Bool :=
  match check with
  | .startsBeforeEnd => start < stop
  | .endsWithinSource => stop ≤ available

def rangeChecks : List RangeCheck := [.startsBeforeEnd, .endsWithinSource]

def validRange (start stop available : Nat) : Bool :=
  rangeChecks.all fun check => check.holds start stop available

theorem selected_range_is_bounded (start stop available : Nat)
    (valid : validRange start stop available = true) : start < stop ∧ stop ≤ available := by
  simpa [validRange, rangeChecks, RangeCheck.holds] using valid

inductive RetentionCheck where
  | beforeEnd

def RetentionCheck.holds (_ : RetentionCheck) (ordinal stop : Nat) : Bool := ordinal < stop

def RetentionCheck.rust : RetentionCheck → String
  | .beforeEnd => "ordinal < stop"

def retained {α : Type} (events : List (Nat × α)) (stop : Nat) : List (Nat × α) :=
  events.filter fun event => RetentionCheck.holds .beforeEnd event.1 stop

theorem excluded_suffix_is_not_current {α : Type} (events : List (Nat × α))
    (event : Nat × α) (stop : Nat) (selected : event ∈ retained events stop) :
    event.1 < stop := by
  simpa [retained, RetentionCheck.holds] using (List.mem_filter.mp selected).2

theorem selected_original_is_unchanged {α : Type} (events : List (Nat × α))
    (event : Nat × α) (stop : Nat) (selected : event ∈ retained events stop) :
    event ∈ events := by
  exact (List.mem_filter.mp selected).1

theorem retained_prefix_is_complete {α : Type} (events : List (Nat × α))
    (event : Nat × α) (stop : Nat) (original : event ∈ events) (before : event.1 < stop) :
    event ∈ retained events stop := by
  simp [retained, RetentionCheck.holds, original, before]

def SourceCheck.rust : SourceCheck → String
  | .length => "previous.len() <= incoming.len()"
  | .prefix => "incoming.get(..previous.len()) == Some(previous)"

def Disposition.rust : Disposition → String
  | .insert => "Insert"
  | .replay => "Replay"
  | .conflict => "Conflict"

def HeadAction.rust : HeadAction → String
  | .select => "Select"
  | .replay => "Replay"
  | .conflict => "Conflict"

def RangeCheck.rust : RangeCheck → String
  | .startsBeforeEnd => "start < stop"
  | .endsWithinSource => "stop <= available"

def cases : List (Bool × Bool) := [(false, false), (false, true), (true, false), (true, true)]

def rustSource : String :=
  "// Generated from conversations/spec/Contract.lean.\n" ++
  "#[derive(Debug, PartialEq, Eq)]\npub enum Disposition {\n    Insert,\n    Replay,\n    Conflict,\n}\n\n" ++
  "pub fn classify(present: bool, identical: bool) -> Disposition {\n    match (present, identical) {\n" ++
  String.join (cases.map fun (present, identical) =>
    s!"        ({present}, {identical}) => Disposition::{(classify present identical).rust},\n") ++
  "    }\n}\n\n" ++
  "pub fn source_continues(previous: &[u8], incoming: &[u8]) -> bool {\n" ++
  "    " ++ String.intercalate " && " (sourceChecks.map SourceCheck.rust) ++ "\n}\n\n" ++
  "#[derive(Debug, PartialEq, Eq)]\npub enum HeadAction {\n    Select,\n    Replay,\n    Conflict,\n}\n\n" ++
  "pub fn classify_head(already_selected: bool, matches_expected: bool) -> HeadAction {\n" ++
  "    match (already_selected, matches_expected) {\n" ++
  String.join (cases.map fun (alreadySelected, matchesExpected) =>
    s!"        ({alreadySelected}, {matchesExpected}) => HeadAction::{(classifyHead alreadySelected matchesExpected).rust},\n") ++
  "    }\n}\n\n" ++
  "pub fn valid_range(start: u64, stop: u64, available: u64) -> bool {\n    " ++
  String.intercalate " && " (rangeChecks.map RangeCheck.rust) ++ "\n}\n\n" ++
  "pub fn before_cut(ordinal: u64, stop: u64) -> bool {\n    " ++
  RetentionCheck.rust .beforeEnd ++ "\n}\n"

end AcConversations
