import Landing

namespace AcLanding

/-! How one reviewer run reaches the landing action: the reviewer's verdict, combined with the
external review, fills the review slot of the supervisor's `ShaFacts`. -/

/-- The supervisor's facts for one observation whose review slot holds `review`. -/
def reviewedFacts (f : ShaFacts) (review : Option String) : ShaFacts :=
  { f with reviewBlocked := reviewBlocked review, reviewPassed := reviewPassed review }

/-- The wait and repair rules below also apply when the external reviewer supplies the
unanswered or blocking verdict. The evidence still has to identify its source. -/
theorem review_action_symmetric (f : ShaFacts) (internal external : Option String) :
    shaAction (reviewedFacts f (combineReview internal external)) =
      shaAction (reviewedFacts f (combineReview external internal)) := by
  simp [combineReview, Bool.or_comm, Bool.and_comm]

/-- A reviewer without a verdict, whether it failed to run or said nothing parseable, holds
the lane: no merge and no repair unless something else asks for one. -/
theorem unanswered_reviewer_waits (f : ShaFacts) (v external : Option String) (blocked : Bool)
    (unanswered : reviewerVerdict v blocked = some "unknown")
    (present : f.present = true) (unmerged : f.merged = false) (notMerging : f.merging = false)
    (clean : f.conflict = false) (externalClear : external ≠ some "blocker") :
    shaAction (reviewedFacts f (combineReview (reviewerVerdict v blocked) external)) = .wait := by
  rw [unanswered]
  have : combineReview (some "unknown") external = some "unknown" := by
    simp [combineReview, reviewBlocked, reviewPassed, externalClear]
  simp [this, shaAction, reviewedFacts, reviewBlocked, reviewPassed, present, unmerged,
    notMerging, clean]

/-- A reviewer's blocker always asks for repair; it never collapses into the wait above. -/
theorem reviewer_blocker_repairs (f : ShaFacts) (v external : Option String) (blocked : Bool)
    (blocks : reviewerVerdict v blocked = some "blocker")
    (present : f.present = true) (unmerged : f.merged = false) (notMerging : f.merging = false) :
    shaAction (reviewedFacts f (combineReview (reviewerVerdict v blocked) external)) = .retry := by
  rw [blocks]
  have : combineReview (some "blocker") external = some "blocker" := by
    simp [combineReview, reviewBlocked]
  simp [this, shaAction, reviewedFacts, reviewBlocked, present, unmerged, notMerging]

end AcLanding
