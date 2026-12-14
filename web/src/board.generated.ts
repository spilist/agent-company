// Generated from journal/spec/Board/Work.lean.
/** Where a task stands in the goal overview, by its phase; reported and cancelled work is never accepted. */
export const tallies = { ready: 'remaining', running: 'remaining', waiting: 'remaining', reported: 'awaiting', accepted: 'accepted', cancelled: 'cancelled' } as const;
export type Tally = typeof tallies[keyof typeof tallies];
export function tallyOf(phase: string): Tally | undefined {
  return (tallies as Record<string, Tally>)[phase];
}
/** Whether a goal has left the goal overview, by [closed][undecided]: a closed goal with undecided work has not. */
const settles = [[false, false], [true, false]] as const;
export function settled(closed: boolean, undecided: boolean): boolean {
  return settles[closed ? 1 : 0][undecided ? 1 : 0];
}
