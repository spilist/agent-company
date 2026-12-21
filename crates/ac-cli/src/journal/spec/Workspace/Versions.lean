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

/-- A plain comment can settle only the sole pending commander target that is unambiguous
from the conversation itself: the only commander text ever posted, or a pre-upgrade comment
without write-time receiver metadata answering an unamended target. A session acknowledgement
is not an input: it cannot prove which version an independently composed reply answered. -/
def plainReplySettles (pending : Nat) (singleUnamended legacyUnamended : Bool) : Bool :=
  pending == 1 && (singleUnamended || legacyUnamended)

theorem plain_reply_needs_a_unique_unamended_target (pending : Nat)
    (singleUnamended legacyUnamended : Bool) :
    plainReplySettles pending singleUnamended legacyUnamended = true ↔
      pending = 1 ∧ (singleUnamended = true ∨ legacyUnamended = true) := by
  simp [plainReplySettles]

theorem a_plain_reply_does_not_choose_a_corrected_target (pending : Nat) (multiple : Bool) :
    plainReplySettles pending multiple false = true → pending = 1 ∧ multiple = true := by
  simp [plainReplySettles]

theorem an_unambiguous_plain_reply_cannot_settle_two_targets (pending : Nat)
    (multiple : 1 < pending) (unamended : Bool) :
    plainReplySettles pending unamended true = false := by
  simp [plainReplySettles, Nat.ne_of_gt multiple]

end AcWorkspace
