// Generated from journal/spec/InputVisibility.lean.
export const inputStates = ['unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'waiting', 'submitted', 'uncertain', 'uncertain', 'read', 'read', 'read', 'read'] as const;
export type InputState = typeof inputStates[number];
export const inputLabels: Record<InputState, string> = { unassigned: 'No receiver assigned', read: 'Read by', uncertain: 'Delivery uncertain; inspect evidence', submitted: 'Notification accepted; not yet read', waiting: 'Waiting to send' };
export function inputState(assigned: boolean, acknowledged: boolean, uncertain: boolean, submitted: boolean): InputState {
  const index = Number(assigned) * 8 + Number(acknowledged) * 4 + Number(uncertain) * 2 + Number(submitted);
  return inputStates[index]!;
}
