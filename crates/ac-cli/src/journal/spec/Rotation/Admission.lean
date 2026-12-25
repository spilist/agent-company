import Lean

namespace AcRotation

inductive Switch where
  | on | off | skipped | unreadable
  deriving Repr, DecidableEq

inductive Allowance where
  | left | uncounted | exhausted | unreadable
  deriving Repr, DecidableEq

inductive CliVerdict where
  | allow | off | skipped | settingsUnreadable | exhausted | quotaUnreadable
  deriving Repr, DecidableEq

def admitCli (switch : Switch) (allowance : Allowance) : CliVerdict :=
  match switch with
  | .unreadable => .settingsUnreadable
  | .off => .off
  | .skipped => .skipped
  | .on =>
    match allowance with
    | .left | .uncounted => .allow
    | .exhausted => .exhausted
    | .unreadable => .quotaUnreadable

theorem admit_cli_allow_iff (s : Switch) (a : Allowance) :
    admitCli s a = .allow ↔ s = .on ∧ (a = .left ∨ a = .uncounted) := by
  cases s <;> cases a <;> decide

def firstModel (allowances : List Allowance) : Option Nat :=
  allowances.findIdx? fun a => !(a == .exhausted)

theorem first_model_skips_only_exhausted (a : Allowance) (rest : List Allowance) :
    firstModel (a :: rest) =
      if a = .exhausted then (firstModel rest).map (· + 1) else some 0 := by
  cases a <;> simp [firstModel, List.findIdx?_cons] <;> decide

end AcRotation
