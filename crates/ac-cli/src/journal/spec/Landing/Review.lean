namespace AcLanding

/-! Review decisions: whose verdict counts and when the queue may ask main for internal review. -/

/-- Rerunning failed jobs can retain a successful docs job from the same run. -/
def docsAttempt (current job : Nat) : Bool := 0 < job && job ≤ current

theorem docs_attempt_is_positive_and_not_future (current job : Nat) :
    docsAttempt current job = true ↔ 1 ≤ job ∧ job ≤ current := by
  simp [docsAttempt]
  omega

/-- Scan newest first. A stale or malformed decision supersedes earlier passes. -/
def reviewSlot (sameTask sameReport wasMain : Bool) : Bool :=
  sameTask && sameReport && wasMain

def reviewCurrent (original sameReceipt internal passing distinctRefs : Bool) : Bool :=
  original && sameReceipt && (!(internal && passing) || distinctRefs)

theorem review_requires_exact_evidence (original same internal passing refs : Bool)
    (h : reviewCurrent original same internal passing refs = true) : original = true ∧ same = true := by
  exact (Bool.and_eq_true_iff.mp (Bool.and_eq_true_iff.mp h).1)

theorem internal_pass_requires_refs (original same refs : Bool)
    (h : reviewCurrent original same true true refs = true) : refs = true := by
  simpa [reviewCurrent] using (Bool.and_eq_true_iff.mp h).2

def continueSilence (sameRevision utcOrdered tickOrdered : Bool) : Bool :=
  sameRevision && utcOrdered && tickOrdered

/-- Alternative review opens after twenty minutes of empty results on the same revision. -/
def alternativeReview (sameRevision allEmpty : Bool) (elapsedMillis : Nat) : Bool :=
  sameRevision && allEmpty && elapsedMillis >= 1200000

theorem alternative_review_requires_empty_wait (sameRevision allEmpty : Bool) (elapsedMillis : Nat)
    (h : alternativeReview sameRevision allEmpty elapsedMillis = true) :
    sameRevision = true ∧ allEmpty = true ∧ elapsedMillis >= 1200000 := by
  simpa [alternativeReview, and_assoc] using h

theorem alternative_review_opens_at_twenty_minutes :
    alternativeReview true true 1200000 = true := by decide

/-- A new check, screen receipt, installation fence or completed cleanup can unblock work.
    The next pass must still select and authorize its own report. -/
def serialRescan (checkChanged captured fenceChanged cleaned : Bool) : Bool :=
  checkChanged || captured || fenceChanged || cleaned

theorem serial_rest_iff_unchanged (checkChanged captured fenceChanged cleaned : Bool) :
    serialRescan checkChanged captured fenceChanged cleaned = false ↔
    checkChanged = false ∧ captured = false ∧ fenceChanged = false ∧ cleaned = false := by
  simp [serialRescan, and_assoc]

/-- A recent request can defer only a fresh start, never an answer or a ready integration. -/
def serialYield (priority ageSeconds : Nat) : Bool :=
  priority == 0 && ageSeconds < 90

theorem yield_only_fresh (priority age : Nat) :
    serialYield priority age = true ↔ priority = 0 ∧ age < 90 := by
  simp [serialYield]

/-- A current unanswered offer can preserve the original grace period, never approve a merge. -/
inductive MainChoice where
  | ignore | openOffer | answered
  deriving DecidableEq, Repr

def mainChoice (selfAsked askedAsMain answeredAsMain grounded quiet pending : Bool) : MainChoice :=
  if selfAsked && askedAsMain && grounded && quiet then
    if answeredAsMain then .answered else if pending then .openOffer else .ignore
  else .ignore

theorem answer_eligibility_unchanged (s q a g quiet pending : Bool) :
    mainChoice s q a g quiet pending = .answered ↔
      (s && q && a && g && quiet) = true := by
  unfold mainChoice
  split <;> simp_all <;> split <;> simp_all <;> grind

theorem only_an_unanswered_offer_keeps_the_clock (s q a g quiet pending : Bool) :
    mainChoice s q a g quiet pending = .openOffer ↔
      (s && q && !a && g && quiet && pending) = true := by
  unfold mainChoice
  split <;> simp_all <;> split <;> simp_all <;> grind

def reviewBlocked (review : Option String) : Bool := review == some "blocker"
def reviewPassed (review : Option String) : Bool := review == some "pass"
def reviewAnswered (choice : Option String) : Bool := reviewPassed choice || reviewBlocked choice

/-- One run of the internal reviewer. `none` is no structured answer: the run failed, its
output was not JSON or it named no verdict. A verdict outside pass, blocker and unknown is no
answer either. For a recognized verdict, any blocked condition blocks the review.
Only a top-level pass with no blocked condition passes. -/
def reviewerVerdict (verdict : Option String) (conditionBlocked : Bool) : Option String :=
  if !(reviewAnswered verdict || verdict == some "unknown") then some "unknown"
  else if reviewBlocked verdict || conditionBlocked then some "blocker"
  else if reviewPassed verdict then some "pass"
  else some "unknown"

/-- Internal and external review fill the one review slot shaAction reads: either blocker
blocks and only two passes pass. -/
def combineReview (internal external : Option String) : Option String :=
  if reviewBlocked internal || reviewBlocked external then some "blocker"
  else if reviewPassed internal && reviewPassed external then some "pass"
  else some "unknown"

theorem reviewer_without_answer_is_unknown (blocked : Bool) :
    reviewerVerdict none blocked = some "unknown" := by
  simp [reviewerVerdict, reviewAnswered, reviewPassed, reviewBlocked]

theorem reviewer_outside_vocabulary_is_unknown (v : String) (blocked : Bool)
    (h : v ≠ "pass" ∧ v ≠ "blocker" ∧ v ≠ "unknown") :
    reviewerVerdict (some v) blocked = some "unknown" := by
  simp [reviewerVerdict, reviewAnswered, reviewPassed, reviewBlocked, h.1, h.2.1, h.2.2]

theorem reviewer_pass_iff (v : Option String) (blocked : Bool) :
    reviewerVerdict v blocked = some "pass" ↔ v = some "pass" ∧ blocked = false := by
  unfold reviewerVerdict reviewAnswered reviewPassed reviewBlocked
  cases blocked <;> by_cases p : v = some "pass" <;> by_cases b : v = some "blocker" <;>
    by_cases u : v = some "unknown" <;> simp_all

theorem reviewer_blocker_iff (v : Option String) (blocked : Bool) :
    reviewerVerdict v blocked = some "blocker" ↔
      v = some "blocker" ∨ (blocked = true ∧ (v = some "pass" ∨ v = some "unknown")) := by
  unfold reviewerVerdict reviewAnswered reviewPassed reviewBlocked
  cases blocked <;> by_cases p : v = some "pass" <;> by_cases b : v = some "blocker" <;>
    by_cases u : v = some "unknown" <;> simp_all

theorem combined_pass_iff (internal external : Option String) :
    combineReview internal external = some "pass" ↔
      internal = some "pass" ∧ external = some "pass" := by
  unfold combineReview reviewPassed reviewBlocked
  by_cases ib : internal = some "blocker" <;> by_cases eb : external = some "blocker" <;>
    by_cases ip : internal = some "pass" <;> by_cases ep : external = some "pass" <;> simp_all

theorem combined_blocker_iff (internal external : Option String) :
    combineReview internal external = some "blocker" ↔
      internal = some "blocker" ∨ external = some "blocker" := by
  unfold combineReview reviewPassed reviewBlocked
  by_cases ib : internal = some "blocker" <;> by_cases eb : external = some "blocker" <;>
    by_cases ip : internal = some "pass" <;> by_cases ep : external = some "pass" <;> simp_all

end AcLanding
