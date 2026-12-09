import Lean
namespace AcInputVisibility

inductive Status where
  | unassigned | read | uncertain | submitted | waiting
  deriving Repr, DecidableEq, BEq

def status (assigned acknowledged uncertain submitted : Bool) : Status :=
  if !assigned then .unassigned
  else if acknowledged then .read
  else if uncertain then .uncertain
  else if submitted then .submitted
  else .waiting

theorem unassigned_is_not_read (acknowledged uncertain submitted : Bool) :
    status false acknowledged uncertain submitted ≠ .read := by simp [status]

theorem acknowledged_is_read (uncertain submitted : Bool) :
    status true true uncertain submitted = .read := by simp [status]

theorem unread_is_not_read (assigned uncertain submitted : Bool) :
    status assigned false uncertain submitted ≠ .read := by
  cases assigned <;> cases uncertain <;> cases submitted <;> decide

def Status.name : Status → String
  | .unassigned => "unassigned" | .read => "read" | .uncertain => "uncertain"
  | .submitted => "submitted" | .waiting => "waiting"

def values : List Bool := [false, true]

def cases : List (Bool × Bool × Bool × Bool) :=
  values.flatMap fun a => values.flatMap fun r => values.flatMap fun u =>
  values.map fun s => (a,r,u,s)

def tsSource : String :=
  "// Generated from journal/spec/InputVisibility.lean.\n" ++
  "export const inputStates = [" ++ String.intercalate ", " (cases.map fun (a,r,u,s) =>
    "'" ++ (status a r u s).name ++ "'") ++ "] as const;\n" ++
  "export type InputState = typeof inputStates[number];\n" ++
  "export const inputLabels: Record<InputState, string> = { unassigned: 'No receiver assigned', read: 'Read by', uncertain: 'Delivery uncertain; inspect evidence', submitted: 'Notification accepted; not yet read', waiting: 'Waiting to send' };\n" ++
  "export function inputState(assigned: boolean, acknowledged: boolean, uncertain: boolean, submitted: boolean): InputState {\n" ++
  "  const index = Number(assigned) * 8 + Number(acknowledged) * 4 + Number(uncertain) * 2 + Number(submitted);\n" ++
  "  return inputStates[index]!;\n}\n"
end AcInputVisibility
