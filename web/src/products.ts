import { acceptedRanks, additionalWait, placeIn, productLine, settled, tallyOf, type Place } from './board.generated.ts';
import { actorName, placeOf, repositoryOf, type Goal, type Listing, type Workspace } from './workspace.ts';

type Work = Goal['work'][number];
/** One task of a goal as a product of the company board lists it (Lean `placeIn`): under the product it runs in. */
export interface Placed { goal: Goal; work: Work; place: Exclude<Place, 'none'>; accepted: { at: string; by: string } | null }
/** A product as the company board draws it: whole while something is open there, otherwise one line. */
export interface Product {
  slug: string; line: boolean; open: Goal[]; closing: Goal[]; running: Placed[]; accepted: Placed[];
  held: number; queued: number; owners: { who: string; count: number }[]; conversations: number;
}

// The first read of a phone carries goals without their work; a conversation then stays with its board.
const workOf = (data: Listing, task: string) => {
  for (const goal of data.goals) { const work = (goal as Partial<Goal>).work?.find(w => w.task === task); if (work) return { goal: goal as Goal, work }; }
  return undefined;
};
/** The product a conversation's rows count toward: the one its task runs in (Lean `placeIn`), else its board's; none for the company's own board. */
export function productOfThread(data: Listing, thread: string): string | null {
  const found = data.threads.find(t => t.id === thread);
  if (!found) return null;
  if (found.target.kind === 'task') { const work = workOf(data, found.target.id); if (work) return work.work.repository; }
  return repositoryOf(data, placeOf(data, found)) || null;
}
/** The product a waiting row counts toward, by the same rule as the work it waits on. */
export const productOfWait = (data: Workspace, wait: NonNullable<Workspace['waiting']>[number]) =>
  wait.kind === 'work' ? workOf(data, wait.task)?.work.repository ?? null : productOfThread(data, wait.thread);

/** The consumer's acceptance of the report the task stands on, as the server dates it (Lean `datesAcceptance`); nothing else dates it. */
const acceptance = (data: Workspace, work: Work) => work.accepted ? { at: work.accepted.at, by: productActor(data, work.accepted.by) } : null;
// Dated before undated (Lean `acceptedRank`), then newer first; the times are the store's ISO strings.
const order = (a: Placed, b: Placed) => acceptedRanks[a.accepted ? 1 : 0] - acceptedRanks[b.accepted ? 1 : 0] || (b.accepted?.at ?? '').localeCompare(a.accepted?.at ?? '');

const bearers = new WeakMap<Workspace['sessions'], Map<string, Set<string>>>();
function named(sessions: Workspace['sessions'], label: string) {
  let names = bearers.get(sessions);
  if (!names) {
    bearers.set(sessions, names = new Map());
    for (const { id, name, label } of sessions) names.set(name ?? label, (names.get(name ?? label) ?? new Set()).add(id));
  }
  return names.get(label) ?? new Set<string>();
}
function productActor(data: Workspace, session: string | null) {
  if (session === data.actor) return 'You';
  if (session === 'commander') return 'Commander';
  if (session === null) return 'Unassigned';
  const label = actorName(data, session), others = named(data.sessions, label);
  const ambiguous = ['You', 'Commander', 'Unassigned'].includes(label) || others.size > (others.has(session) ? 1 : 0);
  return ambiguous ? `${label} (${session})` : label;
}

export function products(data: Workspace): Product[] {
  const homes = new Map(data.threads.map(t => [t.id, productOfThread(data, t.id)]));
  return data.repositories.map(({ slug }) => {
    const rows: Placed[] = data.goals.flatMap(goal => goal.work.flatMap(work => {
      const place = placeIn(slug, work.repository, goal.repository);
      return place === 'none' ? [] : [{ goal, work, place, accepted: tallyOf(work.phase) === 'accepted' ? acceptance(data, work) : null }];
    }));
    const own = data.goals.filter(g => g.repository === slug && !settled(g.closed, g.work.some(w => w.undecided)));
    const running = rows.filter(r => tallyOf(r.work.phase) === 'remaining' || tallyOf(r.work.phase) === 'awaiting');
    const accepted = rows.filter(r => tallyOf(r.work.phase) === 'accepted').sort(order);
    // What waits on the viewer: each decision and each conversation that needs them, once.
    const yours = new Set([...(data.decisions ?? []).filter(d => d.repository === slug).map(d => d.thread), ...data.threads.filter(t => t.status.needs_me && homes.get(t.id) === slug).map(t => t.id)]);
    // The server emits one wait per task. Only the viewer's own row can overlap yours.
    const counts = new Map<string | null, number>();
    if (yours.size) counts.set(data.actor, yours.size);
    let queued = 0, held = 0;
    for (const wait of data.waiting ?? []) {
      if (productOfWait(data, wait) !== slug) continue;
      if (wait.kind === 'work' && wait.held) { held++; continue; }
      if (wait.kind === 'work' && wait.queued) { queued++; continue; }
      if (!additionalWait(wait.session === data.actor, wait.thread !== null && yours.has(wait.thread))) continue;
      counts.set(wait.session, (counts.get(wait.session) ?? 0) + 1);
    }
    const owners = Array.from(counts, ([session, count]) => ({ who: productActor(data, session), count }));
    return {
      slug, held, queued, line: productLine(own.length > 0, running.length > 0, owners.length + held + queued > 0),
      open: own.filter(g => !g.closed), closing: own.filter(g => g.closed), running, accepted, owners,
      conversations: [...homes.values()].filter(home => home === slug).length,
    };
  });
}
