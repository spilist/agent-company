import { screenHeaders, type First, type Listing, type Workspace } from './workspace.ts';

export type Intent = { kind: 'scope'; key: string; thread?: string } | { kind: 'whole' } | null;

export function labelOf(source: Pick<Listing, 'labels' | 'boards'>, id: string) {
  const thread = source.labels?.threads.find(t => t.id === id);
  if (thread) return { title: thread.title || id, board: thread.board ?? 'other' };
  const task = source.labels?.tasks.find(t => t.open && t.id === id), key = `mission:${task?.mission}`;
  return task && { title: task.title, board: source.boards.list.some(b => b.key === key) ? key : 'other' };
}
export const boardKeyOf = (source: First | Workspace, id: string) => source.boards.list.find(b => b.threads.includes(id))?.key ?? ('labels' in source ? labelOf(source, id)?.board : undefined) ?? '';
export const lacking = (data: Workspace) => !!data.scope || !!data.partial?.length || data.wiki.publications.some(p => p.head && p.state === 'published' && p.observation === 'matching' && p.html == null);
export function forgetHeld(id: string) {
  for (const key of Object.keys(localStorage)) {
    if (!key.startsWith('ac.compose.')) continue;
    try {
      const draft = JSON.parse(localStorage.getItem(key) ?? '{}');
      if (draft.keeping?.id !== id) continue;
      delete draft.keeping;
      if (draft.body || draft.images?.length) localStorage.setItem(key, JSON.stringify(draft)); else localStorage.removeItem(key);
    } catch { continue; }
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
export function nextThread(data: Workspace, held: Held, selected: string, spanning: boolean, search: URLSearchParams): string {
  const id = search.get('id') ?? '', wiki = search.get('wiki');
  const reading = wiki ? data.wiki.publications.find(p => p.id === wiki)?.thread : search.get('read') === 'thread' ? id : search.get('read') === 'decision' ? data.questions.find(q => q.id === id)?.thread : undefined;
  const lacks = (one: string) => data.threads.some(t => t.id === one && held[t.id] !== t.coverage.digest), shown = reading || selected;
  return spanning && !(shown && lacks(shown)) ? data.threads.find(t => lacks(t.id))?.id ?? shown : shown;
}
export const partial = (held: Held, data: Workspace) => data.threads.filter(t => held[t.id] !== t.coverage.digest).map(t => t.id);
/** A refresh always carries the commander's latest message of a conversation, so Recent can lack a message only where there is one, or a relay still owed a reply. */
export const recentLacks = (data: Workspace) => !!data.partial?.some(id => data.actor !== 'commander' || data.comments.some(c => c.thread === id && c.actor === data.actor) || data.owed_replies?.some(r => r.thread === id && !data.comments.some(c => c.id === r.comment)));
