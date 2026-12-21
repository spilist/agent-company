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
in request order. Other than the original singleton, the author must have read its version,
or the comment predates write-time responsibility records and the target is still unamended. -/
def plainReplySettles (pending : Nat) (singleUnamended legacyUnamended acknowledgedLatest : Bool) : Bool :=
  pending == 1 && (singleUnamended || legacyUnamended || acknowledgedLatest)

theorem plain_reply_needs_a_unique_read_target (pending : Nat)
    (singleUnamended legacyUnamended acknowledgedLatest : Bool) :
    plainReplySettles pending singleUnamended legacyUnamended acknowledgedLatest = true ↔
      pending = 1 ∧ (singleUnamended = true ∨ legacyUnamended = true ∨ acknowledgedLatest = true) := by
  simp [plainReplySettles, or_assoc]

theorem reading_both_does_not_choose_a_target (pending : Nat) (legacy : Bool) (multiple : 1 < pending) :
    plainReplySettles pending false legacy true = false := by
  simp [plainReplySettles, Nat.ne_of_gt multiple]

theorem a_new_note_after_a_follow_up_needs_a_read (pending : Nat) :
    plainReplySettles pending false false false = false := by
  simp [plainReplySettles]

end AcWorkspace
