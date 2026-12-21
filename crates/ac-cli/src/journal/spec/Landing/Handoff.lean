namespace AcLanding

/-! The ac queue's single same-tree rerun of a failed Verify run, and the handoff that reopens a
repair nobody resumed. -/

/-- A recorded rerun answers the failure CI now shows only when it names that run. Another run,
such as a rebuilt integration on a moved base, has had no rerun yet. -/
def rerunAsked (recorded sameRun : Bool) : Bool := recorded && sameRun

theorem another_run_gets_its_own_rerun (recorded : Bool) :
    rerunAsked recorded false = false := by simp [rerunAsked]

/-- Whether CI still shows the failure the recorded rerun was asked from: the asked attempt or an
earlier one, within half an hour of asking. A later attempt is the rerun's own result, and a rerun
still unseen after half an hour counts as spent. A request is never sent again, whatever its error,
since `gh` cannot tell a refusal from a lost reply: it can neither repeat the rerun nor hold the
report forever. -/
def rerunWaits (observed asked ageS : Nat) : Bool := observed ≤ asked && ageS < 1800

theorem stale_attempt_waits (attempt : Nat) : rerunWaits attempt attempt 0 = true := by
  simp [rerunWaits]

theorem later_attempt_is_the_rerun (observed asked ageS : Nat) (h : asked < observed) :
    rerunWaits observed asked ageS = false := by
  simp [rerunWaits]; omega

theorem unseen_rerun_expires (observed asked : Nat) : rerunWaits observed asked 1800 = false := by
  simp [rerunWaits]

/-- A Verify failure as the ac queue acts on it: none, or a failure whose single same-tree rerun
is not asked yet (`fresh`), asked but not yet visible (`pending`), or already spent. -/
inductive Failure where
  | none | fresh | pending | spent
  deriving DecidableEq, Repr

def failure (failed rerunPending rerunSpent : Bool) : Failure :=
  if !failed then .none
  else if rerunPending then .pending
  else if rerunSpent then .spent
  else .fresh

theorem failure_none_iff (failed pending spent : Bool) :
    failure failed pending spent = .none ↔ failed = false := by
  cases failed <;> cases pending <;> cases spent <;> simp [failure]

theorem first_failure_is_fresh : failure true false false = .fresh := by rfl

/-- A reported task whose repair the queue requested, or whose repair bound it reported spent,
returns to ready by main's rejection when nobody resumed it in time: five minutes, or an hour while
a slot is recorded for the task or held by its sortie's owner, since that worker may be repairing;
past the hour the slot is treated as abandoned. An automatic resume named for the task holds it for
three hours, since a live one assigns itself within seconds; landing still pursuing that report holds
it outright. The rejection keeps the report, its
checkpoint commit and the request. -/
def repairGraceMs (starting held : Bool) : Nat :=
  if starting then 10800000 else if held then 3600000 else 300000

def repairHandoff (reported requested progressing restarting : Bool) (graceMs ageMs : Nat) : Bool :=
  reported && requested && !progressing && !restarting && graceMs ≤ ageMs

/-- An automatic restart for the task whose start or reservation is under five minutes old may be
about to assign itself, however old the request is, so it only delays the handoff. A start time
that is not recorded is not recent: the three hours still reopen an abandoned holder. -/
def restartingMs : Nat := 300000

def isRestarting (sinceStartMs : Option Nat) : Bool :=
  match sinceStartMs with
  | some ms => decide (ms < restartingMs)
  | none => false

theorem repair_handoff_iff (reported requested progressing restarting : Bool) (graceMs ageMs : Nat) :
    repairHandoff reported requested progressing restarting graceMs ageMs = true ↔
      reported = true ∧ requested = true ∧ progressing = false ∧ restarting = false ∧
        graceMs ≤ ageMs := by
  cases reported <;> cases requested <;> cases progressing <;> cases restarting <;>
    simp [repairHandoff]

theorem repair_handoff_waits_for_grace :
    repairHandoff true true false false (repairGraceMs false false) 299999 = false ∧
      repairHandoff true true false false (repairGraceMs false false) 300000 = true ∧
      repairHandoff true true false false (repairGraceMs false true) 3599999 = false ∧
      repairHandoff true true false false (repairGraceMs false true) 3600000 = true ∧
      repairHandoff true true false false (repairGraceMs true false) 10799999 = false ∧
      repairHandoff true true false false (repairGraceMs true true) 10800000 = true := by decide

theorem a_restarting_holder_is_never_displaced (graceMs ageMs : Nat) :
    repairHandoff true true false true graceMs ageMs = false := by
  simp [repairHandoff]

theorem a_restart_is_recent_for_five_minutes :
    isRestarting (some 299999) = true ∧ isRestarting (some 300000) = false ∧
      isRestarting none = false := by decide

theorem a_starting_resume_waits_longest (held : Bool) :
    repairGraceMs false held ≤ repairGraceMs true held := by
  cases held <;> decide

theorem a_held_slot_only_delays_the_handoff (starting : Bool) :
    repairGraceMs starting false ≤ repairGraceMs starting true := by
  cases starting <;> decide

end AcLanding
