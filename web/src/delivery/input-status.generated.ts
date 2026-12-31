// Generated from delivery/spec/Delivery.lean.
export const inputStates = ['written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'written', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'unassigned', 'waiting', 'waiting', 'attempted', 'observed', 'held', 'held', 'attempted', 'observed'] as const;
export type InputState = typeof inputStates[number];
export const hookRecorded = 'Hook request recorded at';
export const inputLabels: Record<InputState, string> = { written: 'Written; not sent', unassigned: 'Posted; no receiver assigned', waiting: 'Waiting to deliver', held: 'Receipt unconfirmed for', attempted: 'Delivery attempted · receipt unconfirmed', observed: 'Input observed for' };
export function inputState(posted: boolean, assigned: boolean, held: boolean, attempted: boolean, observed: boolean): InputState {
  const index = Number(posted) * 16 + Number(assigned) * 8 + Number(held) * 4 + Number(attempted) * 2 + Number(observed);
  return inputStates[index]!;
}
