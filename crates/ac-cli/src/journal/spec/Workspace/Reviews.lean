/-! Review records: which reviews count, who settles their findings, and what a review may be
recorded with. Emitted from `Workspace.lean`. -/
namespace AcWorkspace

def reviewEligible (subject independent complete available disposed blockers : Bool) : Bool :=
  subject && independent && complete && available && disposed && !blockers

/-- A review is bound when its exact head matches the report head it is shown for and its
receipt pointer is present, over a credited source. An uncredited source or a missing receipt
cannot stand as approval. -/
def reviewBound (credited commitMatches receiptPresent : Bool) : Bool :=
  credited && commitMatches && receiptPresent

theorem an_unbound_review_is_never_eligible (subject independent complete available disposed blockers credited commitMatches : Bool) :
    reviewEligible subject independent complete available disposed blockers = true →
    reviewBound credited commitMatches false = false := by intro _; simp [reviewBound]

theorem a_changed_head_never_binds (credited receiptPresent : Bool) :
    reviewBound credited false receiptPresent = false := by simp [reviewBound]

/-- Who may settle a delivered finding: a holder of the publish grant, as before, or the author of
the proposal the review was delivered on, who delegated the review and integrates its findings. -/
def disposer (publish author : Bool) : Bool := publish || author

theorem a_publisher_still_disposes (author : Bool) : disposer true author = true := by simp [disposer]

theorem a_stranger_without_publish_never_disposes : disposer false false = false := by decide

/-- Whether a review may be recorded with the commit it names. A review without a commit, or naming
the head its proposal now expects, is recorded; so is a candidate head no report of the task has
named yet, which counts only once a report names it. A head that a report named and that is no
longer expected is refused, so a review of a superseded head is never written as current. -/
def reviewCommitRecordable (namesCommit matchesExpected namedByReport : Bool) : Bool :=
  !namesCommit || matchesExpected || !namedByReport

theorem a_superseded_head_is_never_recorded :
    reviewCommitRecordable true false true = false := by decide

theorem a_candidate_head_is_recorded_before_its_report :
    reviewCommitRecordable true false false = true := by decide

/-- A review is recorded with a block only when it names a finding, so every block can be settled
by a disposition of a delivered finding. -/
def blockNamesFinding (blockVerdict findingsEmpty : Bool) : Bool := !blockVerdict || !findingsEmpty

theorem a_bare_block_is_never_recorded : blockNamesFinding true true = false := by decide

/-- A receipt is accepted when it is a nonblank pointer to the saved delivered result that no other
review of the proposal already cites, so one saved result backs one review. It need not be a
message of the proposal's conversation, whose coverage the proposal froze. -/
def receiptAccepted (nonblank cited : Bool) : Bool := nonblank && !cited

theorem a_cited_receipt_is_refused (nonblank : Bool) : receiptAccepted nonblank true = false := by
  simp [receiptAccepted]

def reviewReady (needed eligible : Nat) (blockers : Bool) : Bool :=
  needed ≤ 2 && eligible ≥ needed && !blockers

theorem unknown_review_never_eligible (subject independent disposed blockers : Bool) :
    reviewEligible subject independent false false disposed blockers = false := by simp [reviewEligible]

theorem changed_subject_never_eligible (independent complete available disposed blockers : Bool) :
    reviewEligible false independent complete available disposed blockers = false := by simp [reviewEligible]

theorem required_review_count (required eligible : Nat) (blockers : Bool) (h : reviewReady required eligible blockers = true) :
    eligible ≥ required := by
  exact of_decide_eq_true (Bool.and_eq_true_iff.mp (Bool.and_eq_true_iff.mp h).1).2

theorem unresolved_review_blocks (required eligible : Nat) : reviewReady required eligible true = false := by
  simp [reviewReady]

theorem routine_summary_without_independent_review : reviewReady 0 0 false = true := by decide

end AcWorkspace
