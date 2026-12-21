// Generated from journal/spec/Board/Work.lean.
/** Where a task stands in the goal overview, by its phase; reported and cancelled work is never accepted. */
export const tallies = { ready: 'remaining', running: 'remaining', waiting: 'remaining', reported: 'awaiting', accepted: 'accepted', cancelled: 'cancelled' } as const;
export type Tally = typeof tallies[keyof typeof tallies];
export function tallyOf(phase: string): Tally | undefined {
  return (tallies as Record<string, Tally>)[phase];
}
export const phaseLabels = { ready: 'Ready for pickup', running: 'In progress', waiting: 'Waiting on a condition', reported: 'Needs consumer assessment', accepted: 'Complete', cancelled: 'Cancelled' } as const;
export function phaseLabel(phase: string): string {
  return (phaseLabels as Record<string, string>)[phase] ?? phase;
}
export const finishedPhaseNames = ['accepted', 'cancelled'] as const;
export function phaseFinished(phase: string): boolean {
  return (finishedPhaseNames as readonly string[]).includes(phase);
}
/** Whether a goal has left the goal overview, by [closed][undecided]: a closed goal with undecided work has not. */
const settles = [[false, false], [true, false]] as const;
export function settled(closed: boolean, undecided: boolean): boolean {
  return settles[closed ? 1 : 0][undecided ? 1 : 0];
}
/** Where a row about a task stands on a product, by [the work runs there][its goal belongs there]. */
const places = [["none", "none"], ["linked", "own"]] as const;
export type Place = typeof places[number][number];
export function placeIn(product: string, ran: string, goal: string): Place {
  return places[product === ran ? 1 : 0][product === goal ? 1 : 0];
}
const additional = [[true, true], [true, false]] as const;
export function additionalWait(viewer: boolean, countedThread: boolean): boolean {
  return additional[viewer ? 1 : 0][countedThread ? 1 : 0];
}
/** Whether a product card draws its waits and accepted rows: not while one of its own open goals is drawn below with its pulse. */
const detailed = [true, false] as const;
export function productDetail(ownOpenGoal: boolean): boolean {
  return detailed[ownOpenGoal ? 1 : 0];
}
/** Whether a product is one line, by [own goal in the overview][work running][decision or wait]. */
const lines = [[[true, false], [false, false]], [[false, false], [false, false]]] as const;
export function productLine(goal: boolean, working: boolean, waiting: boolean): boolean {
  return lines[goal ? 1 : 0][working ? 1 : 0][waiting ? 1 : 0];
}
/** Whether an assessment dates a task's acceptance, by [task accepted][assessment accepts][about the report the task stands on]. */
const dates = [[[false, false], [false, false]], [[false, false], [false, true]]] as const;
export function datesAcceptance(accepted: boolean, accepts: boolean, current: boolean): boolean {
  return dates[accepted ? 1 : 0][accepts ? 1 : 0][current ? 1 : 0];
}
/** Accepted work is ordered by this rank first, dated before undated, then newer first. */
export const acceptedRanks = [1, 0] as const;
export const latestShown = 3;
export const moreShown = 20;
