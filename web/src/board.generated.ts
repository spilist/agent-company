// Generated from journal/spec/Board/Work.lean.
/** Where a task stands in the goal overview, by its phase; reported and cancelled work is never accepted. */
export const tallies = { ready: 'remaining', running: 'remaining', waiting: 'remaining', reported: 'awaiting', accepted: 'accepted', cancelled: 'cancelled' } as const;
export type Tally = typeof tallies[keyof typeof tallies];
export function tallyOf(phase: string): Tally | undefined {
  return (tallies as Record<string, Tally>)[phase];
}
