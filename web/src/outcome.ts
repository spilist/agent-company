export type GoalOutcome = 'achieved' | 'stopped' | 'legacy';
export function goalOutcomeLabel(outcome?: GoalOutcome | null): string {
  return outcome === 'achieved' ? 'Achieved' : outcome === 'stopped' ? 'Stopped' : outcome === 'legacy' ? 'Legacy closed' : 'Closed';
}
