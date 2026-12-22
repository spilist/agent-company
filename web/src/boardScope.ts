import { unsent } from './publicationReading.ts';
import { isSettled, screenHeaders, type First, type Listing, type Workspace } from './workspace.ts';

export type Intent = { kind: 'scope'; key: string; thread?: string } | { kind: 'whole' } | null;

export function labelOf(source: Pick<Listing, 'labels' | 'boards'>, id: string) {
  const thread = source.labels?.threads.find(t => t.id === id);
  if (thread) return { title: thread.title || id, board: thread.board ?? 'other' };
  const task = source.labels?.tasks.find(t => t.open && t.id === id), key = `mission:${task?.mission}`;
  return task && { title: task.title, board: source.boards.list.some(b => b.key === key) ? key : 'other' };
}
export const boardKeyOf = (source: First | Workspace, id: string) => source.boards.list.find(b => b.threads.includes(id))?.key ?? ('labels' in source ? labelOf(source, id)?.board : undefined) ?? '';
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
const stateOf = (t: Workspace['threads'][number]) => `${t.coverage.digest}:${t.latest_sequence}`;
export function heldBy(before: Held, answer: Workspace, screen: boolean, selected: string): Held {
  const of = (rows: Workspace['threads']) => Object.fromEntries(rows.map(t => [t.id, stateOf(t)]));
  if (!screen) return of(answer.threads);
  return { ...before, ...answer.screen_pending ? { [selected]: '' } : of(answer.threads.filter(t => t.id === selected)) };
}
const lacks = (held: Held, data: Workspace) => {
  const cut = new Set([...data.comments.filter(c => c.preview), ...data.wiki.publications.filter(unsent), ...data.wiki.proposals.filter(p => !p.reviews)].map(row => row.thread));
  return (t: Workspace['threads'][number]) => held[t.id] !== stateOf(t) || cut.has(t.id);
};
export function nextThread(data: Workspace, held: Held, selected: string, spanning: boolean, search: URLSearchParams): string {
  const id = search.get('id') ?? '', wiki = search.get('wiki');
  const reading = wiki ? data.wiki.publications.find(p => p.id === wiki)?.thread : search.get('read') === 'thread' ? id : search.get('read') === 'decision' ? data.questions.find(q => q.id === id)?.thread : undefined;
  const shown = reading || selected;
  if (!spanning) return shown;
  const lacking = data.threads.filter(lacks(held, data));
  return lacking.some(t => t.id === shown) ? shown : lacking[0]?.id ?? shown;
}
export const recentLacks = (data: Workspace) => [...data.lacking ?? []].some(id => data.actor !== 'commander' || data.comments.some(c => c.thread === id && c.actor === data.actor) || data.owed_replies?.some(r => r.thread === id && !data.comments.some(c => c.id === r.comment)));
export const lacking = (held: Held, data: Workspace) => new Set(data.threads.filter(lacks(held, data)).map(t => t.id));
export const covers = (data: Workspace, thread?: string) => thread ? !data.lacking?.has(thread) && (!data.scope || data.threads.some(t => t.id === thread)) : !data.scope && !data.lacking?.size;

const over = <T extends { id: string }>(rows: T[], before: T[] = []) => { const ids = new Set(rows.map(row => row.id)); return [...rows, ...before.filter(row => !ids.has(row.id))]; };
const calls = (t: Workspace['threads'][number]) => t.status.needs_me || t.status.also_needs_me;
export function carry(first: First | null, data: Workspace, selected: string): First {
  const own = new Set([selected, ...data.boards.list.find(b => b.key === data.scope)?.threads ?? []]), said = new Set(data.comments.map(c => c.thread));
  const drawn = new Set(first?.goals.filter(g => g.pulse).map(g => g.mission));
  return {
    ...first, view: 'first', written: first?.written ?? 0, actor: data.actor, decisions: data.decisions, boards: data.boards, labels: data.labels, repositories: data.repositories, home: data.home ?? first?.home, seat: data.seat ?? first?.seat,
    goal_proposals: [...first?.goal_proposals?.filter(row => !own.has(row.thread)) ?? [], ...data.owed_replies?.filter(row => row.goal_proposal && own.has(row.thread)) ?? []],
    questions: over(data.questions, first?.questions), threads: over(data.threads, first?.threads.filter(t => !calls(t))),
    goals: data.goals.map(g => (g.closed && !g.work.length ? drawn.has(g.mission) : !isSettled(g)) ? g : { ...g, pulse: undefined }),
    sessions: over<Listing['sessions'][number]>(data.sessions, first?.sessions), frames: over<Listing['frames'][number]>(data.frames, first?.frames),
    comments: [...data.comments, ...first?.comments.filter(c => !said.has(c.thread)) ?? []],
    journal: { tasks: over<Listing['journal']['tasks'][number]>(data.journal.tasks, first?.journal.tasks), missions: over(data.journal.missions, first?.journal.missions) },
    wiki: { publications: over<Listing['wiki']['publications'][number]>(data.wiki.publications, first?.wiki.publications) },
  };
}
export function asksOf() {
  const asks = new Map<string, boolean>(), open = (id: string) => asks.get(id) !== false;
  const proposals = (data: Listing) => data.goal_proposals ?? data.owed_replies ?? [];
  return {
    settled: (id: string) => { asks.set(id, false); },
    drawn<T extends First | Workspace>(data: T, current: boolean): T {
      if (current) {
        for (const id of asks.keys()) asks.set(id, false);
        for (const id of [...(data.decisions ?? []).map(d => d.question), ...proposals(data).map(p => p.comment), ...data.threads.filter(calls).map(t => t.id)]) asks.set(id, true);
        return data;
      }
      const shut = data.decisions?.some(d => !open(d.question)) || proposals(data).some(p => p.goal_proposal && !open(p.comment)) || data.threads.some(t => calls(t) && !open(t.id));
      if (!shut) return data;
      const kept = <R extends { comment: string; goal_proposal?: unknown }>(rows?: R[]) => rows?.filter(row => !row.goal_proposal || open(row.comment));
      return { ...data, decisions: data.decisions?.filter(d => open(d.question)), goal_proposals: kept((data as Listing).goal_proposals), owed_replies: kept((data as Listing).owed_replies),
        threads: data.threads.map(t => calls(t) && !open(t.id) ? { ...t, status: { ...t.status, needs_me: false, also_needs_me: false } } : t) };
    },
  };
}
