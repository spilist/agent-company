import Lean
namespace AcWorkspace

/-- A reply or resolution names both the message and the exact text it read. -/
def replyMatches (currentComment currentDigest answeredComment answeredDigest : String) : Bool :=
  currentComment == answeredComment && currentDigest == answeredDigest

theorem reply_matches_exactly (cc cd ac ad : String) :
    replyMatches cc cd ac ad = true ↔ cc = ac ∧ cd = ad := by
  simp [replyMatches]

theorem a_stale_reply_does_not_match (cc cd ac ad : String) (stale : ad ≠ cd) :
    replyMatches cc cd ac ad = false := by
  have hne : cd ≠ ad := fun h => stale h.symm
  simp [replyMatches, hne]

/-- A digest is a known version only when it is one of the message's stored text digests. -/
def knownVersion (versions : List String) (digest : String) : Bool := versions.contains digest

theorem known_version_membership (versions : List String) (digest : String) :
    knownVersion versions digest = true ↔ versions.contains digest = true := by rfl

theorem an_unknown_digest_is_not_a_version (versions : List String) (digest : String)
    (unknown : versions.contains digest = false) : knownVersion versions digest = false :=
  unknown

/-- A plain comment can settle only the sole pending commander target at that point
in request order. Other than the original singleton, the author must have read its version. -/
def plainReplySettles (pending : Nat) (singleUnamended acknowledgedLatest : Bool) : Bool :=
  pending == 1 && (singleUnamended || acknowledgedLatest)

theorem plain_reply_needs_a_unique_read_target (pending : Nat) (singleUnamended acknowledgedLatest : Bool) :
    plainReplySettles pending singleUnamended acknowledgedLatest = true ↔
      pending = 1 ∧ (singleUnamended = true ∨ acknowledgedLatest = true) := by
  simp [plainReplySettles]

theorem reading_both_does_not_choose_a_target (pending : Nat) (multiple : 1 < pending) :
    plainReplySettles pending false true = false := by
  simp [plainReplySettles, Nat.ne_of_gt multiple]

end AcWorkspace
