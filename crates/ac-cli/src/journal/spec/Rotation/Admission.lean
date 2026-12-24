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

structure Pick where
  index : Nat
  allowance : Allowance
  found : Bool
  unreadable : Bool
  deriving Repr, DecidableEq

def pickModel (allowances : List Allowance) : Pick :=
  allowances.foldl (fun state allowance =>
    if state.found then state
    else if allowance == .left || allowance == .uncounted then
      { state with allowance := allowance, found := true }
    else
      { state with index := state.index + 1, unreadable := state.unreadable || allowance == .unreadable })
    { index := 0, allowance := .exhausted, found := false, unreadable := false }

def pickedAllowance (pick : Pick) : Allowance :=
  if pick.found then pick.allowance
  else if pick.unreadable then .unreadable else .exhausted

def cliVerdict (switch : Switch) (allowance : Allowance) : CliVerdict :=
  match switch with
  | .unreadable => .settingsUnreadable
  | .off => .off
  | .skipped => .skipped
  | .on =>
    match allowance with
    | .left | .uncounted => .allow
    | .exhausted => .exhausted
    | .unreadable => .quotaUnreadable

structure Admission where
  verdict : CliVerdict
  index : Nat
  deriving Repr, DecidableEq

def admissionOf (switch : Switch) (pick : Pick) : Admission :=
  { verdict := cliVerdict switch (pickedAllowance pick), index := pick.index }

def admitCli (switch : Switch) (allowances : List Allowance) : Admission :=
  admissionOf switch (pickModel allowances)

theorem unreadable_models_never_allow (s : Switch) :
    (admitCli s [.unreadable]).verdict ≠ .allow := by cases s <;> decide

theorem exhausted_model_falls_to_the_next_one (s : Switch) :
    (admitCli s [.exhausted, .left]).index = 1 := by cases s <;> decide

end AcRotation
