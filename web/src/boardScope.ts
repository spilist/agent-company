import { screenHeaders, type First, type Workspace } from './workspace.ts';

export type Intent = { kind: 'scope'; key: string; thread?: string } | { kind: 'whole' } | null;

export const boardKeyOf = (source: First | Workspace, id: string) => source.boards.list.find(b => b.threads.includes(id))?.key ?? '';
const isBoard = (part: string) => part === 'other' || part.includes(':');
export const scopeOfPath = (parts: string[]) => parts.find(isBoard) ?? '';
export const threadOfPath = (parts: string[]) => { const at = parts.findIndex(isBoard); return at >= 0 ? parts[at + 1] || undefined : undefined; };

export function scopeHeaders(key: string, held: Workspace | null, heldScope: string, selected: string, wanted: Intent): Record<string, string> {
  const own = held && heldScope === key ? screenHeaders(held, selected) : wanted?.kind === 'scope' && wanted.thread ? { 'AC-Refresh': '1', 'AC-Thread': wanted.thread, 'AC-After-Amendment': '0' } : { 'AC-Refresh': '1' };
  return { ...own, 'AC-Scope': key, 'AC-Wait': 'bounded' };
}

export async function stillBuilding(response: Response): Promise<number | null> {
  if (response.status !== 503 || (await response.clone().json().catch(() => null))?.building !== true) return null;
  return 1000 * Math.min(5, Math.max(1, Number(response.headers.get('Retry-After')) || 1));
}

export type Held = Record<string, string>;
export function heldBy(before: Held, answer: Workspace, screen: boolean, selected: string): Held {
  const of = (rows: Workspace['threads']) => Object.fromEntries(rows.map(t => [t.id, t.coverage.digest]));
  if (!screen) return of(answer.threads);
  return answer.screen_pending ? before : { ...before, ...of(answer.threads.filter(t => t.id === selected)) };
}
export const partial = (held: Held, data: Workspace) => data.threads.some(t => held[t.id] !== t.coverage.digest);
