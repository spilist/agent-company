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
    (h : reviewCurrent original same internal passing refs = true) : original = true ∧ same = true := by simp_all [AcLanding.reviewCurrent]

theorem internal_pass_requires_refs (original same refs : Bool)
    (h : reviewCurrent original same true true refs = true) : refs = true := by simp_all [AcLanding.reviewCurrent]

def continueSilence (sameRevision utcOrdered tickOrdered : Bool) : Bool :=
  sameRevision && utcOrdered && tickOrdered

/-- Alternative review opens after twenty minutes of empty results on the same revision. -/
def alternativeReview (sameRevision allEmpty : Bool) (elapsedMillis : Nat) : Bool :=
  sameRevision && allEmpty && elapsedMillis >= 1200000

theorem alternative_review_requires_empty_wait (sameRevision allEmpty : Bool) (elapsedMillis : Nat)
    (h : alternativeReview sameRevision allEmpty elapsedMillis = true) :
    sameRevision = true ∧ allEmpty = true ∧ elapsedMillis >= 1200000 := by simp_all [AcLanding.alternativeReview]

theorem alternative_review_opens_at_twenty_minutes :
    alternativeReview true true 1200000 = true := by decide

/-- A silent main lets the external review's own conclusion count for a routine report
only when main recorded no verdict. Missing or unknown conclusions stay with main. -/
inductive ExternalVerdict where
  | leave | merge | changes
  deriving Repr, DecidableEq

def externalVerdict (elapsedMillis : Nat) (routine decided known merge : Bool) : ExternalVerdict :=
  if !(routine && !decided && known && elapsedMillis >= 1200000) then .leave
  else if merge then .merge else .changes

theorem external_verdict_requires_silence_and_no_main_decision
    (elapsedMillis : Nat) (routine decided known merge : Bool)
    (h : externalVerdict elapsedMillis routine decided known merge = .merge) :
    elapsedMillis >= 1200000 ∧ routine = true ∧ decided = false ∧ known = true ∧ merge = true := by
  unfold externalVerdict at h
  split at h
  · simp at h
  · split at h <;> simp_all

theorem changes_conclusion_is_never_merge
    (elapsedMillis : Nat) (routine decided : Bool) :
    externalVerdict elapsedMillis routine decided true false ≠ .merge := by
  unfold externalVerdict
  split <;> simp_all

/-- A new check, screen receipt, installation fence or completed cleanup can unblock work.
    The next pass must still select and authorize its own report. -/
def serialRescan (checkChanged captured fenceChanged cleaned : Bool) : Bool :=
  checkChanged || captured || fenceChanged || cleaned

theorem serial_rest_iff_unchanged (checkChanged captured fenceChanged cleaned : Bool) :
    serialRescan checkChanged captured fenceChanged cleaned = false ↔
    checkChanged = false ∧ captured = false ∧ fenceChanged = false ∧ cleaned = false := by simp [serialRescan, and_assoc]

/-- A recent request can defer only a fresh start, never an answer or a ready integration. -/
def serialYield (priority ageSeconds : Nat) : Bool :=
  priority == 0 && ageSeconds < 90

theorem yield_only_fresh (priority age : Nat) :
    serialYield priority age = true ↔ priority = 0 ∧ age < 90 := by simp [serialYield]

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
      (s && q && a && g && quiet) = true := by grind [AcLanding.mainChoice]

theorem only_an_unanswered_offer_keeps_the_clock (s q a g quiet pending : Bool) :
    mainChoice s q a g quiet pending = .openOffer ↔
      (s && q && !a && g && quiet && pending) = true := by grind [AcLanding.mainChoice]

def reviewBlocked (review : Option String) : Bool := review == some "blocker"
def reviewPassed (review : Option String) : Bool := review == some "pass"
def reviewAnswered (choice : Option String) : Bool := reviewPassed choice || reviewBlocked choice

end AcLanding
