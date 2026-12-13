import Lean

namespace AcDelivery

/-- What a receiver holds of a message is the number of the last amendment it was given with it,
zero for the original text, or nothing. It is owed the message while it holds nothing, and owed a
correction while it holds a text older than the latest. -/
def outstanding (held : Option Nat) (latest : Nat) : Bool := !held.any (latest ≤ ·)

/-- An outstanding text is a correction when the receiver already holds an earlier text of the message;
a message amended before it was received leaves once, with its latest text. -/
def correction (held : Option Nat) (latest : Nat) : Bool := held.any (· < latest)

theorem a_text_is_owed_exactly_to_a_receiver_holding_nothing_or_an_older_text
    (held : Option Nat) (latest : Nat) :
    outstanding held latest = true ↔ held = none ∨ ∃ had, held = some had ∧ had < latest := by
  cases held <;> simp [outstanding]

theorem a_correction_goes_exactly_to_a_receiver_that_holds_an_older_text
    (held : Option Nat) (latest : Nat) :
    correction held latest = true ↔ ∃ had, held = some had ∧ had < latest := by
  cases held <;> simp [correction]

theorem every_correction_is_outstanding (held : Option Nat) (latest : Nat)
    (corrects : correction held latest = true) : outstanding held latest = true := by
  cases held <;> simp_all [correction, outstanding]

/-- Giving a receiver the latest text ends what it is owed, so one amendment is delivered once. -/
theorem nothing_is_owed_once_the_latest_text_is_held (latest : Nat) :
    outstanding (some latest) latest = false := by simp [outstanding]

theorem an_unamended_message_is_never_corrected (held : Option Nat) :
    correction held 0 = false := by cases held <;> simp [correction]

/-- What a receiver holds after it acknowledges by hand that it read the text numbered `read`:
that text, unless it already holds a later one. An acknowledgement names the text that was read,
so a receiver that read only an earlier text is still owed the correction. -/
def acknowledged (held : Option Nat) (read : Nat) : Nat :=
  match held with
  | some had => if had < read then read else had
  | none => read

theorem an_acknowledgement_holds_exactly_the_later_of_the_text_read_and_the_text_held
    (held : Option Nat) (read : Nat) :
    acknowledged held read = match held with | some had => max had read | none => read := by
  cases held with
  | none => simp [acknowledged]
  | some had => simp only [acknowledged]; split <;> omega

/-- Acknowledging an earlier text than the latest leaves the correction owed. -/
theorem a_correction_stays_owed_after_acknowledging_an_earlier_text
    (held : Option Nat) (read latest : Nat) (earlier : read < latest)
    (owed : outstanding held latest = true) :
    outstanding (some (acknowledged held read)) latest = true := by
  cases held with
  | none => simp [acknowledged, outstanding]; omega
  | some had =>
    have older : had < latest := by simpa [outstanding] using owed
    simp only [acknowledged]; split <;> simp [outstanding] <;> omega

/-- What a receiver holds once an attempt that gave it the text numbered `gave` was refused: what
it held before that attempt (`corrects`, nothing for a first text), but only while it still holds
the refused text, and never less than the highest text it acknowledged by hand (`read`). A text it
was given or acknowledged since, including the refused text itself, stays held. -/
def restored (held : Option Nat) (gave : Nat) (read corrects : Option Nat) : Option Nat :=
  match held with
  | some had =>
    if had == gave then
      match read with
      | some text => some (acknowledged corrects text)
      | none => corrects
    else some had
  | none => none

theorem a_refusal_takes_back_exactly_the_text_its_attempt_gave_down_to_what_was_read_by_hand
    (held : Option Nat) (gave : Nat) (read corrects : Option Nat) :
    restored held gave read corrects =
      if held = some gave then (match read with | some text => some (acknowledged corrects text) | none => corrects)
      else held := by
  cases held <;> simp [restored]

/-- One event of a receiver's hold on one message: the controller records that an attempt gives
it the latest text, the receiver acknowledges a text by hand, or overlord refuses an attempt. -/
inductive Event where
  | give (latest : Nat)
  | read (text : Nat)
  | refuse (gave : Nat) (corrects : Option Nat)

/-- What the store keeps of one receiver and message: the text it holds, and the highest text it
acknowledged by hand, which the request log keeps. A verdict notice records the original as held
only where nothing is held, which is a `give 0` from nothing. -/
structure Hold where
  held : Option Nat
  read : Option Nat

/-- The store after an event, through the same rules the controller and the acknowledgement run. -/
def Hold.after (s : Hold) : Event → Hold
  | .give latest => { s with held := some latest }
  | .read text => { held := some (acknowledged s.held text), read := some (acknowledged s.read text) }
  | .refuse gave corrects => { s with held := restored s.held gave s.read corrects }

/-- An attempt is recorded only for a text the receiver is owed. -/
def Hold.allows (s : Hold) : Event → Bool
  | .give latest => outstanding s.held latest
  | _ => true

/-- Every text acknowledged by hand is held. -/
def Hold.keeps (s : Hold) : Prop := ∀ text, s.read = some text → ∃ had, s.held = some had ∧ text ≤ had

theorem an_event_keeps_every_text_read_by_hand (s : Hold) (event : Event)
    (keeps : s.keeps) (allowed : s.allows event = true) : (s.after event).keeps := by
  intro text h
  cases event with
  | give latest =>
    obtain ⟨had, hh, le⟩ := keeps text h
    simp [Hold.allows, outstanding, hh] at allowed
    exact ⟨latest, rfl, by omega⟩
  | read t =>
    simp only [Hold.after] at h ⊢
    refine ⟨_, rfl, ?_⟩
    cases hr : s.read with
    | none => simp [hr, acknowledged] at h; subst h; cases s.held <;> simp [acknowledged] <;> split <;> omega
    | some r =>
      simp [hr, acknowledged] at h
      obtain ⟨had, hh, le⟩ := keeps r hr
      simp [hh, acknowledged]; split at h <;> split <;> omega
  | refuse gave corrects =>
    simp only [Hold.after] at h ⊢
    obtain ⟨had, hh, le⟩ := keeps text h
    simp only [restored, hh, h]
    split
    · cases corrects <;> simp [acknowledged] <;> split <;> omega
    · exact ⟨had, rfl, le⟩

/-- The store after a sequence of events; an attempt the receiver is not owed is never recorded. -/
def Hold.run (s : Hold) : List Event → Hold
  | [] => s
  | event :: rest => (if s.allows event then s.after event else s).run rest

theorem every_text_read_by_hand_stays_held (events : List Event) :
    ∀ s : Hold, s.keeps → (s.run events).keeps := by
  induction events with
  | nil => intro s keeps; exact keeps
  | cons event rest ih =>
    intro s keeps
    simp only [Hold.run]
    split
    · exact ih _ (an_event_keeps_every_text_read_by_hand s event keeps (by assumption))
    · exact ih _ keeps

/-- Whatever the order of attempts, refusals and acknowledgements, a receiver is never owed again a
text it acknowledged by hand; only an amendment that makes a newer text the latest is owed. -/
theorem a_text_read_by_hand_is_never_owed_again (events : List Event) (text latest : Nat)
    (read : (Hold.run ⟨none, none⟩ events).read = some text) (newest : latest ≤ text) :
    outstanding (Hold.run ⟨none, none⟩ events).held latest = false := by
  obtain ⟨had, hh, le⟩ :=
    every_text_read_by_hand_stays_held events ⟨none, none⟩ (by intro _ h; cases h) text read
  simp [outstanding, hh]; omega

end AcDelivery
