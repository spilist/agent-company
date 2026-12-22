import { screenHeaders, type First, type Listing, type Workspace } from './workspace.ts';

export type Intent = { kind: 'scope'; key: string; thread?: string } | { kind: 'whole' } | null;

/** The name row of a conversation this board's read left out: its title and the board that holds it. */
export function labelOf(source: Pick<Listing, 'labels' | 'boards'>, id: string) {
  const thread = source.labels?.threads.find(t => t.id === id);
  if (thread) return { title: thread.title || id, board: thread.board ?? 'other' };
  const task = source.labels?.tasks.find(t => t.open && t.id === id), key = `mission:${task?.mission}`;
  return task && { title: task.title, board: source.boards.list.some(b => b.key === key) ? key : 'other' };
}
export const boardKeyOf = (source: First | Workspace, id: string) => source.boards.list.find(b => b.threads.includes(id))?.key ?? ('labels' in source ? labelOf(source, id)?.board : undefined) ?? '';
/** Whether a view that reaches past one board has to read the full board first. */
export const lacking = (data: Workspace) => !!data.scope || !!data.partial || data.wiki.publications.some(p => p.head && p.state === 'published' && p.observation === 'matching' && p.html == null);
/** Drops the browser's copy of a message the workspace has taken, so no editor offers it as unsent again. */
export function forgetHeld(id: string) {
  for (const key of Object.keys(localStorage)) {
    if (!key.startsWith('ac.compose.')) continue;
    try {
      const draft = JSON.parse(localStorage.getItem(key) ?? '{}');
      if (draft.keeping?.id !== id) continue;
      delete draft.keeping;
      if (draft.body || draft.images?.length) localStorage.setItem(key, JSON.stringify(draft)); else localStorage.removeItem(key);
    } catch { /* @recovery An unreadable draft stays for its own editor to report. */ }
  }
}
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
