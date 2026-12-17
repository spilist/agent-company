/-! Review records: which reviews count, who settles their findings, and what a review may be
recorded with. Emitted from `Workspace.lean`. -/
namespace AcWorkspace

structure ReviewFacts where
  subject : Bool
  independent : Bool
  complete : Bool
  available : Bool
  disposed : Bool
  blockers : Bool
  commitMatches : Bool
  expectsHead : Bool
  receiptPresent : Bool
  deriving Repr, DecidableEq

/-- A review counts only for the same subject and the commit the task's report expects. When no
report expects a head and the review names none, no receipt is needed. -/
def reviewEligible (r : ReviewFacts) : Bool :=
  r.subject && r.independent && r.complete && r.available && r.disposed && !r.blockers &&
    r.commitMatches && (!r.expectsHead || r.receiptPresent)

theorem a_review_counts_exactly_when_every_fact_holds_and_nothing_blocks (r : ReviewFacts) :
    reviewEligible r = true ↔
      r.subject = true ∧ r.independent = true ∧ r.complete = true ∧ r.available = true ∧
      r.disposed = true ∧ r.blockers = false ∧ r.commitMatches = true ∧
      (r.expectsHead = true → r.receiptPresent = true) := by
  cases h : r.expectsHead <;> simp [reviewEligible, h, and_assoc]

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

theorem review_refused_exactly_when_superseded (namesCommit matchesExpected namedByReport : Bool) :
    reviewCommitRecordable namesCommit matchesExpected namedByReport = false ↔
      namesCommit = true ∧ matchesExpected = false ∧ namedByReport = true := by
  simp [reviewCommitRecordable, and_assoc]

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

theorem review_is_ready_exactly_with_at_most_two_required_all_eligible_and_no_blocker
    (required eligible : Nat) (blockers : Bool) :
    reviewReady required eligible blockers = true ↔
      required ≤ 2 ∧ required ≤ eligible ∧ blockers = false := by
  simp [reviewReady, and_assoc]

end AcWorkspace
