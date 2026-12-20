export function remainingText(remaining: number): string {
  return remaining > 0 && remaining < 1 ? '<1' : String(Math.floor(remaining));
}
