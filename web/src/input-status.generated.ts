// Generated from journal/spec/Delivery.lean.
export const inputStates = ['written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'waiting', 'seen', 'sent', 'seen', 'seen', 'seen', 'sent', 'seen'] as const;
export type InputState = typeof inputStates[number];
export const handed = 'Handed to the agent\'s hook at';
export const inputLabels: Record<InputState, string> = { written: 'Written; not sent', unassigned: 'Posted; no receiver assigned', waiting: 'Waiting to deliver', sent: 'Delivered; not yet seen', seen: 'Seen by' };
export function inputState(posted: boolean, assigned: boolean, acknowledged: boolean, sent: boolean, seen: boolean): InputState {
  const index = Number(posted) * 16 + Number(assigned) * 8 + Number(acknowledged) * 4 + Number(sent) * 2 + Number(seen);
  return inputStates[index]!;
}
