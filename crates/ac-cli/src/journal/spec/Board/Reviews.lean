/-! The review status a report card shows. Emitted from `Board.lean`. -/
namespace AcBoard

/-- The review status one line on a report card shows for that report's own commit, computed by
the server from the reviews on the proposals of the task's conversations. A commitless report is
unknown. Any unresolved finding on any of those reviews, whatever head or plan it was delivered
on, is blocked, whatever else passed; so is a delivered block without findings at the report's
commit, which only a stored record from before such blocks were refused can be. Coverage counts only
reviews recorded with the report's exact commit, per proposal: fewer credited reviews than that
proposal's critique selection, or a selection of zero, is unknown, never a pass; the server reads
the card as covered when some proposal of the task meets its own selection, and shows the receipt
of that proposal's first credited review. A block delivered at the report's commit is shown as
overruled once all its findings are settled, by a fix without a new head or by a rejection, so a
disposition never turns a reviewer's block into a pass. The web client draws the
status and repeats no rule. -/
inductive ReviewStatus where
  | unknown | pass | overruled | blocked
  deriving Repr, DecidableEq

/-- A delivered finding stays unresolved until it has a disposition, and a disposition that
promises a fix (Act Before Ship or Bundle Anyway) needs resolution evidence too. -/
def findingUnresolved (disposed promisesFix resolved : Bool) : Bool :=
  !disposed || (promisesFix && !resolved)

theorem an_undisposed_finding_is_unresolved (promisesFix resolved : Bool) :
    findingUnresolved false promisesFix resolved = true := by simp [findingUnresolved]

theorem a_promised_fix_without_evidence_is_unresolved :
    findingUnresolved true true false = true := by decide

/-- A review blocks when it delivered a block without naming a finding, or any of its findings is
unresolved. -/
def reviewBlocking (blockVerdict findingsEmpty anyUnresolved : Bool) : Bool :=
  (blockVerdict && findingsEmpty) || anyUnresolved

theorem a_bare_block_blocks : reviewBlocking true true false = true := by decide

/-- Credited reviews cover a commit when the proposal selected review at all and at least that
many distinct contexts and perspectives were credited at that commit. -/
def reviewCovered (needed credited : Nat) : Bool := 0 < needed && needed ≤ credited

theorem a_zero_selection_never_covers (credited : Nat) : reviewCovered 0 credited = false := by
  simp [reviewCovered]

def reviewStatus (hasCommit blocked covered deliveredBlock : Bool) : ReviewStatus :=
  if !hasCommit then .unknown
  else if blocked then .blocked
  else if !covered then .unknown
  else if deliveredBlock then .overruled
  else .pass

theorem a_commitless_report_is_unknown (blocked covered deliveredBlock : Bool) :
    reviewStatus false blocked covered deliveredBlock = .unknown := by simp [reviewStatus]

theorem an_unresolved_finding_is_never_a_pass (hasCommit covered deliveredBlock : Bool) :
    reviewStatus hasCommit true covered deliveredBlock ≠ .pass := by
  cases hasCommit <;> simp [reviewStatus]

theorem uncovered_is_never_a_pass (hasCommit blocked deliveredBlock : Bool) :
    reviewStatus hasCommit blocked false deliveredBlock ≠ .pass := by
  cases hasCommit <;> cases blocked <;> simp [reviewStatus]

theorem a_delivered_block_is_never_a_pass (hasCommit blocked covered : Bool) :
    reviewStatus hasCommit blocked covered true ≠ .pass := by
  cases hasCommit <;> cases blocked <;> cases covered <;> simp [reviewStatus]

/-- How a report card's preview reads: nothing recorded for that commit, the preview service
cannot answer, or the preview address of that report's own commit. The first two carry no
address, so they cannot show another commit's screen or an earlier success. The web client
draws this; Rust has no enforcement point for it, so it is not emitted. -/
inductive Preview where
  | none | failed | ready
  deriving Repr, DecidableEq

/-- The preview of a report follows from that report alone: no commit means no preview, a
commit that cannot be reached through the file screen fails visibly, and a reachable commit
opens its own preview. It never borrows another commit's preview. -/
def previewOf (hasCommit filesBase : Bool) : Preview :=
  if !hasCommit then .none
  else if !filesBase then .failed
  else .ready

/-- The preview address for a report: the file screen with exactly that report's commit. -/
def previewUrl (base commit : String) : String := base ++ "?commit=" ++ commit

theorem a_report_without_a_commit_has_no_preview (filesBase : Bool) :
    previewOf false filesBase = .none := by simp [previewOf]

theorem a_commit_without_a_file_screen_fails_rather_than_shows_another_screen (filesBase : Bool)
    (h : filesBase = false) : previewOf true filesBase = .failed := by simp [previewOf, h]

theorem a_reachable_commit_previews_its_own_address (base commit : String) :
    previewOf true true = .ready ∧ previewUrl base commit = base ++ "?commit=" ++ commit := by
  simp [previewOf, previewUrl]

theorem a_failed_or_missing_preview_never_opens_an_address (hasCommit filesBase : Bool)
    (h : previewOf hasCommit filesBase ≠ .ready) :
    previewOf hasCommit filesBase = .none ∨ previewOf hasCommit filesBase = .failed := by
  cases hasCommit <;> cases filesBase <;> simp [previewOf] at h ⊢ <;> simp [h]

end AcBoard
