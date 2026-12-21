import Lean
import Translate

namespace AcCompose

/-- The most drafts one identity keeps; a draft holds at most one message's bytes. -/
def draftLimit : Nat := 200

/-- What becomes of a request to keep, change, remove or send a draft. -/
inductive Draft where
  | accepted | foreign | stale | spent | full
  deriving Repr, DecidableEq

/-- A draft belongs to the identity that wrote it, and only that identity sees it. -/
def mine (owner viewer : String) : Bool := owner == viewer

/-- Keeping a draft under an id. `stored` is the revision the id holds now, `own` whether the
requester wrote it, `expected` the revision the requester last read (zero for a new draft), `count`
the drafts the requester keeps and `spent` whether a request was already recorded under the id. -/
def keep (stored : Option Nat) (own : Bool) (expected count : Nat) (spent : Bool) : Draft :=
  match stored with
  | some revision =>
    if !own then .foreign else if !(revision == expected) then .stale else .accepted
  | none =>
    if spent then .spent else if !(expected == 0) then .stale
    else if decide (draftLimit ≤ count) then .full else .accepted

/-- Removing a draft; one that is already gone stays gone. -/
def remove (stored : Option Nat) (own : Bool) (expected : Nat) : Draft :=
  match stored with
  | some revision =>
    if !own then .foreign else if !(revision == expected) then .stale else .accepted
  | none => .accepted

/-- Posting a message under a key. When the key names a draft, the draft leaves exactly as it is
stored, by its own author; any other key posts as before. -/
def post (drafted own same : Bool) : Draft :=
  if !drafted then .accepted else if !own then .foreign else if !same then .stale else .accepted

def Draft.refusal : Draft → String
  | .accepted => ""
  | .foreign => "This draft belongs to another identity"
  | .stale => "The draft changed elsewhere; read it again before changing or sending it"
  | .spent => "A request was already recorded under this id; keep the draft under a new one"
  | .full => "This identity keeps the most drafts allowed; send or remove some first"

theorem a_draft_is_kept_exactly_by_its_author_at_the_revision_read_or_as_a_new_one_with_room
    (stored : Option Nat) (own : Bool) (expected count : Nat) (spent : Bool) :
    keep stored own expected count spent = .accepted ↔
      (∃ revision, stored = some revision ∧ own = true ∧ revision = expected) ∨
      (stored = none ∧ spent = false ∧ expected = 0 ∧ count < 200) := by
  cases stored <;> cases own <;> cases spent <;> simp [keep, draftLimit] <;> grind

theorem a_draft_is_removed_exactly_by_its_author_at_the_revision_read_or_when_already_gone
    (stored : Option Nat) (own : Bool) (expected : Nat) :
    remove stored own expected = .accepted ↔
      stored = none ∨ ∃ revision, stored = some revision ∧ own = true ∧ revision = expected := by
  cases stored <;> cases own <;> simp [remove] <;> grind

theorem a_draft_leaves_exactly_as_stored_and_by_its_author (drafted own same : Bool) :
    post drafted own same = .accepted ↔ drafted = false ∨ (own = true ∧ same = true) := by
  cases drafted <;> cases own <;> cases same <;> decide

/-- Another identity never changes, removes or sends a draft, whatever else it presents. -/
theorem another_identity_never_changes_removes_or_sends_a_draft
    (revision expected count : Nat) (spent same : Bool) :
    keep (some revision) false expected count spent = .foreign ∧
      remove (some revision) false expected = .foreign ∧ post true false same = .foreign := by
  simp [keep, remove, post]

theorem a_draft_is_mine_exactly_when_i_wrote_it (owner viewer : String) :
    mine owner viewer = true ↔ owner = viewer := by simp [mine]

/-- What becomes of a request to amend a sent message. -/
inductive Amending where
  | accepted | answer | blank | unchanged
  deriving Repr, DecidableEq

/-- A sent message takes a new text unless it answers a question, since work may already rest on
that answer, or the text is blank or the one it has. -/
def amending (answer blank unchanged : Bool) : Amending :=
  if answer then .answer else if blank then .blank else if unchanged then .unchanged else .accepted

def Amending.refusal : Amending → String
  | .accepted => ""
  | .answer => "An answer to a question is not amended, because work may already rest on it. Post a message saying what changed; whoever asked replaces the question with a question that names it in supersedes, and that one is answered"
  | .blank => "Message must contain 1 to 65536 bytes of nonblank text"
  | .unchanged => "The amended text is the message's current text"

theorem a_message_is_amended_exactly_with_a_new_nonblank_text_and_never_an_answer
    (answer blank unchanged : Bool) :
    amending answer blank unchanged = .accepted ↔
      answer = false ∧ blank = false ∧ unchanged = false := by
  cases answer <;> cases blank <;> cases unchanged <;> decide

theorem an_answer_is_never_amended (blank unchanged : Bool) :
    amending true blank unchanged = .answer := by simp [amending]

/-- What a key press in a text input asks for. -/
inductive Key where
  | nothing | write | send
  deriving Repr, DecidableEq

/-- Enter with Ctrl or ⌘ keeps the text as written, and with Shift as well also sends everything
written; Enter alone is a line break, and a key that ends an input-method composition asks nothing. -/
def key (enter modifier shift composing : Bool) : Key :=
  if !enter || !modifier || composing then .nothing else if shift then .send else .write

theorem a_key_acts_exactly_as_enter_with_a_modifier_outside_composition
    (enter modifier shift composing : Bool) :
    (key enter modifier shift composing = .write ↔
      enter = true ∧ modifier = true ∧ shift = false ∧ composing = false) ∧
    (key enter modifier shift composing = .send ↔
      enter = true ∧ modifier = true ∧ shift = true ∧ composing = false) := by
  cases enter <;> cases modifier <;> cases shift <;> cases composing <;> decide

def Key.name : Key → String
  | .nothing => "nothing" | .write => "write" | .send => "send"

def Amending.name : Amending → String
  | .accepted => "accepted" | .answer => "answer" | .blank => "blank" | .unchanged => "unchanged"

def readable : String :=
  "Written text its author has not sent is a draft. A draft is kept outside the message record: it has no source and no digest, enters no conversation's coverage, starts no delivery, and is seen, changed, removed and sent only by the identity that wrote it. A change or removal names the revision it read and is refused when the draft changed since. A draft is sent by posting its message under the draft's id; it leaves exactly as stored and the post removes it. One identity keeps at most 200 drafts. A sent message is amended with a new nonblank text, and an answer to a question is never amended.\n"

/-- A conversation fold belongs to the commander and the exact messages seen.
    Reopening keeps the revision so an earlier write cannot win again. -/
def mayFold (commander sameMessages sameRevision : Bool) : Bool :=
  commander && sameMessages && sameRevision

def folded (done sameMessages : Bool) : Bool := done && sameMessages

/-- A linked outcome settles its commander request only on the current text and
with an existing record: an answer needs its response, a refusal or resolution
needs a reason, work needs an accepted or cancelled task, and another kind does
not settle. -/
def outcomeHandled (kind : String) (current present taskFinished reasoned : Bool) : Bool :=
  current && present &&
    if kind == "answered" then true
    else if kind == "declined" || kind == "resolved" then reasoned
    else if kind == "work" then taskFinished
    else false

def outcomeHandledKinds : List String := ["answered", "declined", "resolved", "work", "other"]

theorem stale_fold_refused (commander sameMessages sameRevision : Bool) :
    mayFold commander sameMessages sameRevision = true ↔
    commander = true ∧ sameMessages = true ∧ sameRevision = true := by
  simp [mayFold, and_assoc]

theorem changed_messages_visible (done : Bool) : folded done false = false := by
  simp [folded]

theorem a_stale_outcome_never_handles (kind : String) (present taskFinished reasoned : Bool) :
    outcomeHandled kind false present taskFinished reasoned = false := by
  simp [outcomeHandled]

theorem unfinished_work_never_handles (current present reasoned : Bool) :
    outcomeHandled "work" current present false reasoned = false := by
  simp [outcomeHandled]

theorem a_refusal_or_resolution_needs_a_reason (current present taskFinished : Bool) :
    outcomeHandled "declined" current present taskFinished false = false ∧
    outcomeHandled "resolved" current present taskFinished false = false := by
  simp [outcomeHandled]

rust_module rules where
  emit_fn mayFold
  emit_fn folded
  emit_fn outcomeHandled
  emit_fn draftLimit
  emit_type Draft
  emit_fn mine
  emit_fn keep
  emit_fn remove
  emit_fn post
  emit_fn Draft.refusal
  emit_type Amending
  emit_fn amending
  emit_fn Amending.refusal

def rustSource : String :=
  "// Generated from journal/spec/Compose.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rules.rust

def bools : List Bool := [false, true]

/-- A draft or batch entry may outlive the start of its command. Only a pending
command has a receipt to wait for. Observation and commitment win over both. -/
def echo (observed committed pending active saving : Bool) : String :=
  if observed then "" else if committed then "Saved"
  else if pending then if active then "Sending…" else "Receipt unknown"
  else if saving then "Saving draft…" else "Waiting for earlier messages…"

theorem echo_disappears_exactly_on_observation (o c p a s : Bool) :
    echo o c p a s = "" ↔ o = true := by
  cases o <;> cases c <;> cases p <;> cases a <;> cases s <;> decide

theorem waits_are_distinct :
    [echo false false false false true, echo false false false false false,
     echo false false true true false, echo false false true false false,
     echo false true false false false].Nodup := by decide

theorem receipt_precedes_draft (p a s : Bool) :
    echo false true p a s = "Saved" ∧
    echo false false true a s = echo false false true a false := by
  constructor <;> rfl

/-- Scan messages newest first. Only a message of mine can claim its conversation. -/
def recent (own alreadyShown : Bool) : Bool := own && !alreadyShown

theorem recent_is_mine_once (own alreadyShown : Bool) :
    recent own alreadyShown = true ↔ own = true ∧ alreadyShown = false := by simp [recent]

/-- Existing active-time budget for one commands fetch, including its response body. -/
def receiptTimeoutMs : Nat := 15000

theorem unknown_exactly_for_unobserved_inactive_pending (o c p a s : Bool) :
    echo o c p a s = "Receipt unknown" ↔
      o = false ∧ c = false ∧ p = true ∧ a = false := by
  cases o <;> cases c <;> cases p <;> cases a <;> cases s <;> decide

/-- Existing local text needs recovery on entry. A mounted editor owns its new text. -/
def recover (pending localText mounted : Bool) : Bool :=
  pending || (localText && !mounted)

/-- A successful new request on the first view needs no conversation observation. -/
def received (first current discuss : Bool) : Bool :=
  first && current && discuss

theorem typing_does_not_escalate (text : Bool) : recover false text true = false := by
  cases text <;> decide

theorem receipt_only_for_current_request (first current discuss : Bool) :
    received first current discuss = true ↔ first = true ∧ current = true ∧ discuss = true := by
  simp [received, and_assoc]

/-- A phone opened at the company's own address reads the small first view of decisions and
boards. It reads the full board as before when the address names a place, when the identity keeps
written drafts, a saved submission or pre-existing text on the device (known only once the
first view names the identity), and once
anything that needs the full board was asked for. -/
def firstRead (narrow root written saved asked : Bool) : Bool :=
  narrow && root && !written && !saved && !asked

theorem the_first_view_is_read_exactly_on_a_phone_at_the_root_with_nothing_written_or_asked
    (narrow root written saved asked : Bool) :
    firstRead narrow root written saved asked = true ↔
      narrow = true ∧ root = true ∧ written = false ∧ saved = false ∧ asked = false := by
  cases narrow <;> cases root <;> cases written <;> cases saved <;> cases asked <;> decide

/-- Whether an arrived state is drawn. A full board always is; a first view only while the first
view is still the one to read and no full board was drawn, so a late first view never replaces it. -/
def takes (gotFirst stillFirst shownFull : Bool) : Bool :=
  !gotFirst || (stillFirst && !shownFull)

theorem a_first_view_never_replaces_a_full_board (stillFirst : Bool) :
    takes true stillFirst true = false ∧ takes false stillFirst true = true := by
  cases stillFirst <;> decide

/-- After a first view arrives or fails, the full board is read at once when it is now the one to
read, so a request made while the first view was on its way is not lost. -/
def again (gotFirst stillFirst : Bool) : Bool := gotFirst && !stillFirst

theorem a_full_board_asked_during_a_first_read_is_read_next (gotFirst stillFirst : Bool) :
    again gotFirst stillFirst = true ↔ gotFirst = true ∧ stillFirst = false := by
  cases gotFirst <;> cases stillFirst <;> decide

/-- A full board read while this page's own draft write or send was on its way may hold drafts
older than that change. It is drawn without its drafts and without its tag, so the next read
answers in full and brings in drafts kept elsewhere; a kept tag always names the drafts shown. -/
def takesDrafts (current unchanged : Bool) : Bool := current && !unchanged

def keepsTag (current : Bool) : Bool := current

def readsAgain (current : Bool) : Bool := !current

/-- Drafts are replaced only by an answer whose tag is kept, so a kept tag names the drafts shown;
an answer whose drafts are skipped keeps no tag and is always read again. -/
theorem a_kept_tag_names_the_drafts_shown (current unchanged : Bool) :
    (keepsTag current = true → takesDrafts current unchanged = true ∨ unchanged = true) ∧
      (keepsTag current = false → takesDrafts current unchanged = false ∧ readsAgain current = true) := by
  cases current <;> cases unchanged <;> decide

def tlaSource : String :=
  "---- MODULE ReceiptRules ----\n" ++
  "ReceiptTimeoutMs == " ++ toString receiptTimeoutMs ++ "\n" ++
  "Unknown(observed, committed, active) == CASE\n" ++
  String.intercalate "\n  [] " (bools.flatMap fun o => bools.flatMap fun c => bools.map fun a =>
    "    observed = " ++ (toString o).toUpper ++ " /\\ committed = " ++ (toString c).toUpper ++
    " /\\ active = " ++ (toString a).toUpper ++ " -> " ++
    (toString (echo o c true a false == "Receipt unknown")).toUpper) ++ "\n====\n"

def tsSource : String :=
  "// Generated from journal/spec/Compose.lean.\n" ++
  "export function recent(own: boolean, alreadyShown: boolean): boolean {\n" ++
  "  return [" ++ String.intercalate ", " (bools.flatMap fun o => bools.map fun a =>
    toString (recent o a)) ++ "][Number(own) * 2 + Number(alreadyShown)]!;\n}\n" ++
  "export const keyActions = [" ++ String.intercalate ", " (bools.flatMap fun e => bools.flatMap fun m =>
    bools.flatMap fun s => bools.map fun c => "'" ++ (key e m s c).name ++ "'") ++ "] as const;\n" ++
  "export type KeyAction = typeof keyActions[number];\n" ++
  "/** What a key press in a text input asks for: `enter` is the Enter key, `modifier` Ctrl or ⌘. */\n" ++
  "export function keyAction(enter: boolean, modifier: boolean, shift: boolean, composing: boolean): KeyAction {\n" ++
  "  return keyActions[Number(enter) * 8 + Number(modifier) * 4 + Number(shift) * 2 + Number(composing)]!;\n}\n" ++
  "export const amendings = [" ++ String.intercalate ", " (bools.flatMap fun a => bools.flatMap fun b =>
    bools.map fun u => "'" ++ (amending a b u).name ++ "'") ++ "] as const;\n" ++
  "export type Amending = typeof amendings[number];\n" ++
  "/** Whether a sent message takes a new text: never an answer, a blank text or the text it has. */\n" ++
  "export function amending(answer: boolean, blank: boolean, unchanged: boolean): Amending {\n" ++
  "  return amendings[Number(answer) * 4 + Number(blank) * 2 + Number(unchanged)]!;\n}\n" ++
  "const echoes = [" ++ String.intercalate ", " (bools.flatMap fun o => bools.flatMap fun c =>
    bools.flatMap fun p => bools.flatMap fun a => bools.map fun s =>
      "'" ++ echo o c p a s ++ "'") ++ "] as const;\n" ++
  "export function echo(observed: boolean, committed: boolean, pending: boolean, active: boolean, saving: boolean) {\n" ++
  "  return echoes[Number(observed) * 16 + Number(committed) * 8 + Number(pending) * 4 + Number(active) * 2 + Number(saving)]!;\n}\n" ++
  "export function recover(pending: boolean, localText: boolean, mounted: boolean): boolean {\n" ++
  "  return [" ++ String.intercalate ", " (bools.flatMap fun p => bools.flatMap fun t =>
    bools.map fun m => toString (recover p t m)) ++ "][Number(pending) * 4 + Number(localText) * 2 + Number(mounted)]!;\n}\n" ++
  "export function received(first: boolean, current: boolean, discuss: boolean): boolean {\n" ++
  "  return [" ++ String.intercalate ", " (bools.flatMap fun f => bools.flatMap fun c =>
    bools.map fun d => toString (received f c d)) ++ "][Number(first) * 4 + Number(current) * 2 + Number(discuss)]!;\n}\n" ++
  "/** Whether this page reads the first view: a phone at the root, nothing written or saved, nothing asked. */\n" ++
  "export function firstRead(narrow: boolean, root: boolean, written: boolean, saved: boolean, asked: boolean): boolean {\n" ++
  "  return [" ++ String.intercalate ", " (bools.flatMap fun n => bools.flatMap fun r => bools.flatMap fun w =>
    bools.flatMap fun s => bools.map fun a => toString (firstRead n r w s a)) ++
  "][Number(narrow) * 16 + Number(root) * 8 + Number(written) * 4 + Number(saved) * 2 + Number(asked)]!;\n}\n" ++
  "/** Whether an arrived state is drawn; a late first view never replaces a full board. */\n" ++
  "export function takes(gotFirst: boolean, stillFirst: boolean, shownFull: boolean): boolean {\n" ++
  "  return [" ++ String.intercalate ", " (bools.flatMap fun g => bools.flatMap fun f => bools.map fun s =>
    toString (takes g f s)) ++ "][Number(gotFirst) * 4 + Number(stillFirst) * 2 + Number(shownFull)]!;\n}\n" ++
  "/** Whether the full board is read at once after a first read ends. */\n" ++
  "export function again(gotFirst: boolean, stillFirst: boolean): boolean {\n" ++
  "  return [" ++ String.intercalate ", " (bools.flatMap fun g => bools.map fun f =>
    toString (again g f)) ++ "][Number(gotFirst) * 2 + Number(stillFirst)]!;\n}\n" ++
  "/** Whether a full board answer replaces the drafts shown: only when no local draft change crossed it. */\n" ++
  "export function takesDrafts(current: boolean, unchanged: boolean): boolean {\n" ++
  "  return [" ++ String.intercalate ", " (bools.flatMap fun c => bools.map fun u =>
    toString (takesDrafts c u)) ++ "][Number(current) * 2 + Number(unchanged)]!;\n}\n" ++
  "/** Whether its tag is kept for the next read; never when its drafts were skipped. */\n" ++
  "export function keepsTag(current: boolean): boolean {\n" ++
  "  return [" ++ String.intercalate ", " (bools.map fun c => toString (keepsTag c)) ++ "][Number(current)]!;\n}\n" ++
  "/** Whether the full board is read again at once; exactly when its drafts were skipped. */\n" ++
  "export function readsAgain(current: boolean): boolean {\n" ++
  "  return [" ++ String.intercalate ", " (bools.map fun c => toString (readsAgain c)) ++ "][Number(current)]!;\n}\n" ++
  "export const outcomeHandledKinds = [" ++ String.intercalate ", " (outcomeHandledKinds.map fun k => "\"" ++ k ++ "\"") ++ "] as const;\n" ++
  "export function outcomeHandled(kind: string, current: boolean, present: boolean, taskFinished: boolean, reasoned: boolean): boolean {\n" ++
  "  const index = (outcomeHandledKinds as readonly string[]).indexOf(kind);\n" ++
  "  if (index < 0) return false;\n" ++
  "  return [" ++ String.intercalate ", " (outcomeHandledKinds.flatMap fun k => bools.flatMap fun c => bools.flatMap fun e => bools.flatMap fun t => bools.map fun r => toString (outcomeHandled k c e t r)) ++ "][index * 16 + Number(current) * 8 + Number(present) * 4 + Number(taskFinished) * 2 + Number(reasoned)]!;\n}\n" ++
  "export const receiptTimeoutMs = " ++ toString receiptTimeoutMs ++ ";\n" ++
  "export const draftLimit = " ++ toString draftLimit ++ ";\n"

end AcCompose
