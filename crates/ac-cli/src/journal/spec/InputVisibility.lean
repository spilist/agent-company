import Lean
namespace AcInputVisibility

inductive Status where
  | unassigned | read | uncertain | retryable | submitted | waiting
  deriving Repr, DecidableEq, BEq

def status (assigned acknowledged uncertain retryable submitted : Bool) : Status :=
  if !assigned then .unassigned
  else if acknowledged then .read
  else if uncertain then .uncertain
  else if retryable then .retryable
  else if submitted then .submitted
  else .waiting

theorem unassigned_is_not_read (acknowledged uncertain retryable submitted : Bool) :
    status false acknowledged uncertain retryable submitted ≠ .read := by simp [status]

theorem acknowledged_is_read (uncertain retryable submitted : Bool) :
    status true true uncertain retryable submitted = .read := by simp [status]

theorem unread_is_not_read (assigned uncertain retryable submitted : Bool) :
    status assigned false uncertain retryable submitted ≠ .read := by
  cases assigned <;> cases uncertain <;> cases retryable <;> cases submitted <;> decide

def Status.name : Status → String
  | .unassigned => "unassigned" | .read => "read" | .uncertain => "uncertain"
  | .retryable => "retryable" | .submitted => "submitted" | .waiting => "waiting"

def values : List Bool := [false, true]

def cases : List (Bool × Bool × Bool × Bool × Bool) :=
  values.flatMap fun a => values.flatMap fun r => values.flatMap fun u =>
  values.flatMap fun t => values.map fun s => (a,r,u,t,s)

def tsSource : String :=
  "// Generated from journal/spec/InputVisibility.lean.\n" ++
  "export const inputStates = [" ++ String.intercalate ", " (cases.map fun (a,r,u,t,s) =>
    "'" ++ (status a r u t s).name ++ "'") ++ "] as const;\n" ++
  "export type InputState = typeof inputStates[number];\n" ++
  "export const inputLabels: Record<InputState, string> = { unassigned: 'No receiver assigned', read: 'Read by', uncertain: 'Delivery uncertain; inspect evidence', retryable: 'Retry authorized; not yet read', submitted: 'Notification accepted; not yet read', waiting: 'Waiting to send' };\n" ++
  "export function inputState(assigned: boolean, acknowledged: boolean, uncertain: boolean, retryable: boolean, submitted: boolean): InputState {\n" ++
  "  const index = Number(assigned) * 16 + Number(acknowledged) * 8 + Number(uncertain) * 4 + Number(retryable) * 2 + Number(submitted);\n" ++
  "  return inputStates[index]!;\n}\n"
end AcInputVisibility
