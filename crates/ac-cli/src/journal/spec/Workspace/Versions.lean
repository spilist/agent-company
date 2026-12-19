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

/-- A plain comment settles a commander request only with an unamended single message or an explicit
hand acknowledgement of the current text recorded before the comment. -/
def plainReplySettles (singleUnamended acknowledgedLatest : Bool) : Bool :=
  singleUnamended || acknowledgedLatest

theorem plain_reply_needs_version_evidence (singleUnamended acknowledgedLatest : Bool)
    (missing : singleUnamended = false ∧ acknowledgedLatest = false) :
    plainReplySettles singleUnamended acknowledgedLatest = false := by
  simp [plainReplySettles, missing.1, missing.2]

end AcWorkspace
