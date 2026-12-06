// Generated from journal/spec/InputVisibility.lean.
export const inputStates = ['unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'waiting', 'submitted', 'retryable', 'retryable', 'uncertain', 'uncertain', 'uncertain', 'uncertain', 'read', 'read', 'read', 'read', 'read', 'read', 'read', 'read'] as const;
export type InputState = typeof inputStates[number];
export const inputLabels: Record<InputState, string> = { unassigned: 'No receiver assigned', read: 'Read by', uncertain: 'Delivery uncertain; inspect evidence', retryable: 'Retry authorized; not yet read', submitted: 'Notification accepted; not yet read', waiting: 'Waiting to send' };
export function inputState(assigned: boolean, acknowledged: boolean, uncertain: boolean, retryable: boolean, submitted: boolean): InputState {
  const index = Number(assigned) * 16 + Number(acknowledged) * 8 + Number(uncertain) * 4 + Number(retryable) * 2 + Number(submitted);
  return inputStates[index]!;
}
