import Translate

namespace AcConversations

/-- The one rule by which a hook forgets a told fault, whatever its kind:
it was seen to succeed and was last seen ten minutes or more ago. -/
def faultForgotten (succeeded : Bool) (age : Nat) : Bool :=
  succeeded && decide (600 ≤ age)

theorem fault_forgotten_exact (succeeded : Bool) (age : Nat) :
    faultForgotten succeeded age = true ↔ succeeded = true ∧ 600 ≤ age := by simp [faultForgotten]

structure Line where
  channel : String
  kind : String
  seen : Nat
  succeeded : Bool
  pending : Option Nat
  detail : String

structure Due where
  detail : String
  since : Nat

structure FaultResult where
  lines : List Line
  due : List Due

structure Reminder where
  identity : String
  since : Option Nat

instance : Translate.Sample Line where
  values _ := pure [
    { channel := "a", kind := "a", seen := 0, succeeded := false, pending := none, detail := "a" },
    { channel := "ab", kind := "ab", seen := 1, succeeded := true, pending := some 1, detail := "ab" }]
  json line := Lean.Json.arr #[Translate.Sample.json line.channel, Translate.Sample.json line.kind, Translate.Sample.json line.seen, Translate.Sample.json line.succeeded, Translate.Sample.json line.pending, Translate.Sample.json line.detail]

def faultLineSeen (was now : Nat) : Nat :=
  if was < now then was else now

def faultLinesAfter (known : List Line) (kind : String) (current : List String) (absentSucceeded : Bool) (now : Nat) : List Line :=
  known.flatMap fun line =>
    if !(line.kind == kind) then [line]
    else if faultForgotten (line.succeeded || (!current.contains line.detail && (absentSucceeded || current.isEmpty)))
        (now - faultLineSeen line.seen now) then []
    else if current.contains line.detail then
      [{ channel := line.channel, kind := line.kind, seen := now, succeeded := false, pending := line.pending, detail := line.detail }]
    else
      [{ channel := line.channel, kind := line.kind, seen := faultLineSeen line.seen now,
         succeeded := line.succeeded || (!current.contains line.detail && (absentSucceeded || current.isEmpty)),
         pending := line.pending, detail := line.detail }]

def faultObserved (known : List Line) (channel kind : String) (details : List String) (tell : Bool) (now : Nat) : FaultResult :=
  details.foldl
    (fun (state : FaultResult) (detail : String) =>
      if !tell then state
      else
        match state.lines.find? (fun line => line.channel == channel && line.kind == kind && line.detail == detail) with
        | some line =>
          match line.pending with
          | some since => { lines := state.lines, due := state.due ++ [{ detail := detail, since := since }] }
          | none => state
        | none => { lines := state.lines ++ [{ channel := channel, kind := kind, seen := now, succeeded := false, pending := some now, detail := detail }], due := state.due ++ [{ detail := detail, since := now }] })
    { lines := known, due := [] }

def faultAcknowledged (known : List Line) (channel kind detail : String) (since : Nat) : List Line :=
  known.map fun line =>
    if line.channel == channel && line.kind == kind && line.detail == detail then
      match line.pending with
      | some pending =>
        if pending == since then
          { channel := line.channel, kind := line.kind, seen := line.seen, succeeded := line.succeeded, pending := none, detail := line.detail }
        else line
      | none => line
    else line

def reminderObserved (held : Reminder) (identity : String) (owed : Bool) (fresh : Nat) : Reminder :=
  if !owed then { identity := identity, since := none }
  else if held.identity == identity then held
  else { identity := identity, since := some fresh }

def reminderAcknowledged (held : Reminder) (identity : String) (since : Nat) : Reminder :=
  match held.since with
  | some pending =>
    if held.identity == identity && pending == since then { identity := held.identity, since := none }
    else held
  | none => held

theorem a_reminder_is_kept_exactly_while_the_same_identity_is_owed
    (held : Reminder) (identity : String) (owed : Bool) (fresh : Nat) :
    (reminderObserved held identity owed fresh).since =
      if !owed then none
      else if held.identity == identity then held.since
      else some fresh := by grind [AcConversations.reminderObserved]

theorem acknowledgement_clears_exactly_the_identical_pending_reminder
    (held : Reminder) (identity : String) (since : Nat) :
    reminderAcknowledged held identity since =
      match held.since with
      | none => held
      | some pending =>
        if held.identity == identity && pending == since then { held with since := none } else held := by
  cases held with
  | mk heldIdentity heldSince =>
    cases heldSince <;> simp [reminderAcknowledged]

theorem an_acknowledgement_keeps_every_line_it_does_not_name
    (known : List Line) (channel kind detail : String) (since : Nat) :
    (faultAcknowledged known channel kind detail since).length = known.length := by simp [AcConversations.faultAcknowledged]

end AcConversations
