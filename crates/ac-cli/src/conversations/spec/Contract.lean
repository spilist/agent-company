namespace AcConversations

def launchHook (pending matched verified fresh compatible : Bool) : Bool :=
  (!pending || matched) && verified && (fresh || compatible)

theorem no_unverified_hook (pending matched fresh compatible : Bool) :
    launchHook pending matched false fresh compatible = false := by
  simp [launchHook]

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

end AcConversations
