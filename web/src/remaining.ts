// Whole-number remaining share for display. A positive fraction below one stays "<1" so a window that still has
// capacity never reads as empty; only a real zero is 0.
export function remainingText(remaining: number): string {
  return remaining > 0 && remaining < 1 ? '<1' : String(Math.floor(remaining));
}
