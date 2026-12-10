namespace AcConversations

/-- A verified main-session ancestor may contribute a user event. Compaction ends the
known suffix without making a claim about the preceding prefix. -/
inductive AncestorStep where
  | reject
  | boundary
  | visit
  deriving Repr, DecidableEq

def ancestorStep (sameSession sidechain compact : Bool) : AncestorStep :=
  if !sameSession || sidechain then .reject
  else if compact then .boundary else .visit

def sourceMember (user : Bool) : Bool := user

theorem foreign_or_sidechain_never_enters_the_prefix (sameSession sidechain compact : Bool)
    (bad : sameSession = false ∨ sidechain = true) :
    ancestorStep sameSession sidechain compact = .reject := by
  cases sameSession <;> cases sidechain <;> cases compact <;> simp_all [ancestorStep]

theorem boundary_never_claims_an_earlier_prefix (sameSession sidechain : Bool) :
    ancestorStep sameSession sidechain true ≠ .visit := by
  cases sameSession <;> cases sidechain <;> decide

theorem only_user_events_are_members (user : Bool) : sourceMember user = true ↔ user = true := by
  simp [sourceMember]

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

/-- Whether an event at `ordinal` lies before the cut at `stop`. -/
def beforeCut (ordinal stop : Nat) : Bool := RetentionCheck.holds .beforeEnd ordinal stop

end AcConversations
