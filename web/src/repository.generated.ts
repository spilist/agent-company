// Generated from journal/spec/Repository.lean.
export const segments = ['missing', 'board', 'repository', 'repository'] as const;
export type Segment = typeof segments[number];
/** What the first segment of an address is: a registered repository, a board of an old address, or neither. */
export function segment(listed: boolean, board: boolean): Segment {
  return segments[Number(listed) * 2 + Number(board)]!;
}
export const home = 'ac';
