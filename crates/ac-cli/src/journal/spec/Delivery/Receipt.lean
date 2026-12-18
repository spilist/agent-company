import Translate
import Delivery.Recipient

namespace AcDelivery

/-- A stored receipt fact row as the SQL projection classifies it. The ignored
constructors are stored records that must be rejected by a raw extraction
condition (digest, identity, tenure, route) and therefore supply no evidence on
that route. `receiverAck` is an acknowledgement by the assigned receiver session
during its old main tenure: the main-route filter rejects it, while an off-main
answer route admits the acknowledgement. -/
inductive StoredReceipt where
  | ignoredDigest | ignoredIdentity | ignoredTenure | receiverAck
  | acknowledged | hook | seen | sent
  deriving Repr, DecidableEq

/-- The evidence string a stored row supplies to `received` on this route. -/
def StoredReceipt.evidence (followsMain : Bool) : StoredReceipt → String
  | .ignoredDigest | .ignoredIdentity | .ignoredTenure => ""
  | .receiverAck => if followsMain then "" else "acknowledged"
  | .acknowledged => "acknowledged"
  | .hook => "hook"
  | .seen => "seen"
  | .sent => "sent"

/-- Whether the list of stored receipt rows suppresses the candidate for this route.
The SQL's ordered `INSERT OR REPLACE` preserves this Boolean: the surviving row is
received exactly when some stored row is received. -/
def receiptEvidence (followsMain : Bool) (rows : List StoredReceipt) : Bool :=
  rows.any fun row => received followsMain (row.evidence followsMain)

theorem receipt_evidence_iff (followsMain : Bool) (rows : List StoredReceipt) :
    receiptEvidence followsMain rows = true ↔
      ∃ row ∈ rows, received followsMain (row.evidence followsMain) = true := by
  simp [receiptEvidence, List.any_eq_true]

instance : Translate.Sample StoredReceipt where
  values _ := pure [.ignoredDigest, .ignoredIdentity, .ignoredTenure, .receiverAck,
    .acknowledged, .hook, .seen, .sent]
  json r := Lean.Json.str (match r with
    | .ignoredDigest => "ignored_digest"
    | .ignoredIdentity => "ignored_identity"
    | .ignoredTenure => "ignored_tenure"
    | .receiverAck => "receiver_ack"
    | .acknowledged => "acknowledged"
    | .hook => "hook"
    | .seen => "seen"
    | .sent => "sent")

def receiptModule : Translate.Module where
  source := ""
  tests := ""
  cases := fun _ => [("receipt_evidence",
    Translate.Cases.rows { nats := Translate.baseNats, strs := Translate.baseStrs } receiptEvidence)]

end AcDelivery
