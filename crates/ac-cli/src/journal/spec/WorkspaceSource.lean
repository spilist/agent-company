import Lean

namespace AcWorkspace

/-- A partition is fenced by the exact source, the preceding proposal and attachment scope. -/
def partitionBasis (sameSource samePrevious textOnly : Bool) : Bool :=
  sameSource && samePrevious && textOnly

def partitionSpan (cursor start finish total : Nat) : Bool :=
  cursor == start && start < finish && finish ≤ total

def partitionComplete (finish total : Nat) : Bool := finish == total

theorem stale_partition_is_denied (previous textOnly : Bool) :
    partitionBasis false previous textOnly = false := by simp [partitionBasis]

theorem a_partition_span_cannot_have_a_gap (cursor start finish total : Nat)
    (h : partitionSpan cursor start finish total = true) : cursor = start := by
  simp [partitionSpan] at h
  exact h.1.1

/-- Destinations are an explicit unknown or an extant target; refusals need a reason. -/
def partitionDestination (kind : String) (found emptyUnknown hasReason : Bool) : Bool :=
  if kind == "unknown" then emptyUnknown
  else (kind == "work" || kind == "answered" || kind == "promise" || kind == "declined") && found && (!(kind == "declined") || hasReason)

/-- A hook observation is bounded and belongs to the current registered provider. -/
def toolObservationAllowed (currentMain supported boundProvider validFields room : Bool) : Bool :=
  currentMain && supported && boundProvider && validFields && room

/-- A supported main Bash tool runs only after its registration outcome is confirmed. -/
def toolHookMayExecute (registrationConfirmed : Bool) : Bool := registrationConfirmed

/-- A marked supported hook must agree with the controller and have a confirmed receipt. -/
def toolHookMarkerAllowed (markerMatchesController registrationConfirmed : Bool) : Bool :=
  markerMatchesController && registrationConfirmed

/-- A repeated tool observation must preserve its entire original payload and stay open. -/
def toolObservationReplayAllowed (samePayload isOpen : Bool) : Bool := samePayload && isOpen

/-- A new task is attached only to the live matching invocation and available bounded queue. -/
def toolClaimAllowed (live isOpen currentMain boundProvider unbound room : Bool) : Bool :=
  live && isOpen && currentMain && boundProvider && unbound && room

/-- Finished tasks release active-claim capacity; an unfamiliar phase remains counted. -/
def toolClaimCountsCapacity (phase : String) : Bool :=
  !(phase == "accepted") && !(phase == "cancelled")

/-- A permanent provider-session retirement needs commander authority and no outstanding work. -/
def toolSessionRetirementAllowed (commander registered inactive noUnsettledReceipt noPendingClaim noPendingFollowup unconfirmedSafe : Bool) : Bool :=
  commander && registered && inactive && noUnsettledReceipt && noPendingClaim && noPendingFollowup && unconfirmedSafe

/-- A retired provider session cannot be bound or register another tool observation. -/
def toolSessionAvailable (retired : Bool) : Bool := !retired

/-- A claimed capture may promote while its paired invocation is live or after it closes. -/
def toolPromotionAllowed (receiptFenced toolMatches headPinned classified scopeAllowed : Bool) : Bool :=
  receiptFenced && toolMatches && headPinned && classified && scopeAllowed

/-- Pinned source pages belong to the commander, main, assignee and named consumer. -/
def toolSourceAccess (commander main assignee consumer : Bool) : Bool :=
  commander || main || assignee || consumer

/-- The whole causal prefix is scoped to commander and main; other roles get limited context. -/
def toolSourceFullAccess (commander main : Bool) : Bool := commander || main

/-- Only the assigned worker may mark its still-pending capture as timed out. -/
def toolSourceTimeoutAllowed (assignee pending : Bool) : Bool := assignee && pending

/-- A report must expose unresolved or unreceived later input. -/
def followupReportClear (pending unknown unread : Bool) : Bool := !pending && !unknown && !unread

/-- A receiver acknowledges exactly the readable immutable source it was due. -/
def followupAckAllowed (currentRecipient matchesHead matchesDigest readable : Bool) : Bool :=
  currentRecipient && matchesHead && matchesDigest && readable

/-- Later input needs explicit task-specific access as well as verified origin and bytes. -/
def followupSendable (descendant verifiedHuman sourceIntegrity taskScopeAuthorized : Bool) : Bool :=
  descendant && verifiedHuman && sourceIntegrity && taskScopeAuthorized

theorem closed_invocation_never_accepts_a_claim (live currentMain boundProvider unbound room : Bool) :
    toolClaimAllowed live false currentMain boundProvider unbound room = false := by simp [toolClaimAllowed]

theorem uncertain_registration_cannot_execute : toolHookMayExecute false = false := by decide

theorem mismatched_marker_cannot_execute (registrationConfirmed : Bool) :
    toolHookMarkerAllowed false registrationConfirmed = false := by simp [toolHookMarkerAllowed]

theorem accepted_claim_does_not_count : toolClaimCountsCapacity "accepted" = false := by decide

theorem cancelled_claim_does_not_count : toolClaimCountsCapacity "cancelled" = false := by decide

theorem retired_session_unavailable : toolSessionAvailable true = false := by decide

theorem noncommander_cannot_retire (registered inactive noUnsettledReceipt noPendingClaim noPendingFollowup unconfirmedSafe : Bool) :
    toolSessionRetirementAllowed false registered inactive noUnsettledReceipt noPendingClaim noPendingFollowup unconfirmedSafe = false := by simp [toolSessionRetirementAllowed]

theorem unconfirmed_claim_cannot_be_silently_abandoned (commander registered inactive noUnsettledReceipt noPendingClaim noPendingFollowup : Bool) :
    toolSessionRetirementAllowed commander registered inactive noUnsettledReceipt noPendingClaim noPendingFollowup false = false := by simp [toolSessionRetirementAllowed]

theorem unscoped_followup_cannot_be_sent (descendant human integrity : Bool) :
    followupSendable descendant human integrity false = false := by simp [followupSendable]

theorem unresolved_source_never_promotes (receiptFenced toolMatches headPinned scopeAllowed : Bool) :
    toolPromotionAllowed receiptFenced toolMatches headPinned false scopeAllowed = false := by simp [toolPromotionAllowed]

theorem unrelated_participant_has_no_source_access :
    toolSourceAccess false false false false = false := by decide

theorem worker_has_no_unrestricted_prefix : toolSourceFullAccess false false = false := by decide

theorem timeout_requires_pending_assignment (assignee pending : Bool) :
    toolSourceTimeoutAllowed assignee pending = true ↔ assignee = true ∧ pending = true := by
  simp [toolSourceTimeoutAllowed]

theorem unknown_followup_fences_report (pending unread : Bool) :
    followupReportClear pending true unread = false := by simp [followupReportClear]

theorem mismatched_head_cannot_be_acknowledged (recipient digest readable : Bool) :
    followupAckAllowed recipient false digest readable = false := by simp [followupAckAllowed]

end AcWorkspace
