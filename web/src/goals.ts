import { oneLine } from './messageText.ts';
import { verdict } from './readiness.ts';
import { holderName, isSettled, parentTitle, type Goal, type HomeBlock, type Listing, type Pulse, type Workspace } from './workspace.ts';

export type State = 'stopped' | 'undecided' | 'waiting' | 'progress' | 'ready';
export type Card = Listing['goals'][number] & Partial<Pick<Goal, 'work' | 'met' | 'dropped'>>;
export type Tally = Record<State | 'accepted' | 'left', number>;
export interface Row { task: string; title: string; repository: string; thread: string | null; state: State; word: string; reason: string; who: string; since: string | null }

const DAY = 86_400_000, NOT_STARTING = 'New work is not starting', SKIPPED = 'Every worker CLI is skipped on this machine in';
const BLOCKS: Record<HomeBlock['state'], [State, string]> = { stopped: ['stopped', 'Stopped'], verify_failed: ['stopped', 'Check failed'], queue_blocked: ['stopped', 'Not queued'], unknown: ['stopped', 'Unknown'], waiting: ['waiting', 'Waiting'], on_hold: ['waiting', 'On hold'], queued: ['waiting', 'In queue'], paused: ['ready', 'Ready'] };
export const STATES: [State, string][] = [['stopped', 'Stopped'], ['undecided', 'Undecided'], ['progress', 'In progress'], ['ready', 'Ready'], ['waiting', 'Waiting']];
const ORDER: State[] = ['stopped', 'undecided', 'waiting', 'progress', 'ready'];
const HOLDS: Record<string, string> = { landing: 'finished reports land first', slots_full: 'every worker slot is in use', overloaded: 'this machine is overloaded' };

export const homeOf = (data: Listing, goal: Card) => data.home?.goals.find(g => g.mission === goal.mission);

export function cardsOf(data: Listing, repo: string): Card[] {
  const known = new Set(data.repositories.map(r => r.slug)), areas = data.boards.list.filter(b => b.kind === 'area');
  const place = (goal: Card) => { const at = areas.findIndex(a => a.goals.includes(goal.mission)); return at < 0 ? areas.length : at; };
  return data.goals.filter((goal: Card) => (!repo || goal.repository === repo) && (goal.work ? !isSettled(goal as Goal) || !known.has(goal.repository) : goal.pulse))
    .toSorted((a, b) => place(a) - place(b));
}

const named = (data: Listing, reason: string) => oneLine(reason.replace(/\bws-[a-z0-9-]*[a-z0-9]/g, id => {
  const title = parentTitle(data, { kind: 'task', id });
  return title === id ? id : `“${title.length > 24 ? `${title.slice(0, 24).trimEnd()}…` : title}”`;
}));

type Work = Goal['work'][number];
export function stateOf(block?: HomeBlock, work?: Pick<Work, 'undecided' | 'phase'>, turn?: Pick<Pulse['turns'][number], 'next'>): [State, string] {
  if (work?.undecided) return ['undecided', 'Undecided'];
  if (block) return BLOCKS[block.state] ?? ['stopped', 'Unknown'];
  if (work?.phase === 'reported' || turn?.next === 'assess') return ['progress', 'Checking'];
  return work?.phase === 'running' || turn?.next === 'work' ? ['progress', 'Working'] : ['ready', 'Ready'];
}

export function rowsOf(data: Listing & Partial<Pick<Workspace, 'waiting' | 'commissions'>>, goal: Card): Row[] {
  const byTask = <T extends { task: string }>(rows: T[] = []) => new Map(rows.map(row => [row.task, row]));
  const blocks = byTask(data.home?.blocked.filter(b => b.mission === goal.mission)), turns = byTask(goal.pulse?.turns), waits = byTask(data.waiting?.filter(w => w.kind === 'work'));
  const works = byTask(goal.work?.filter(w => w.phase !== 'accepted' && w.phase !== 'cancelled'));
  const main = data.commissions?.find(c => c.role === 'main' && !c.revoked_at)?.session;
  return (goal.work ? [...works.keys()] : [...new Set([...blocks.keys(), ...turns.keys()])]).map((task): Row => {
    const work = works.get(task), turn = turns.get(task), block = blocks.get(task), wait = waits.get(task);
    const [state, word] = stateOf(block, work, turn), thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === task);
    const asked = state === 'undecided' ? data.questions.find(q => q.current && !q.answer && (q.thread === thread?.id || q.affects.some(a => a.kind === 'task' && a.id === task))) : undefined;
    const session = asked?.respondent ?? (work?.phase === 'reported' ? wait?.session : state === 'progress' ? thread?.session : null) ?? null;
    const holder = asked ? undefined : turn ?? block, whole = block?.reason.endsWith('…') && work?.why?.startsWith(block.reason.slice(0, -1)) ? work.why : block?.reason;
    return {
      task, state, word, title: oneLine((work ?? turn ?? block)!.title), repository: work?.repository ?? turn?.repository ?? goal.repository,
      thread: turn?.thread ?? block?.thread ?? thread?.id ?? null,
      reason: block?.state === 'paused' ? NOT_STARTING : named(data, asked ? asked.body : whole ?? (state === 'undecided' ? work!.standing : '')),
      who: state === 'ready' ? '' : holder ? holder.who ? holderName(data, holder) : '' : session ? holderName(data, { who: session, main: session === main, former: false }) : '',
      since: turn?.since ?? block?.since ?? work?.since ?? null,
    };
  }).toSorted((a, b) => ORDER.indexOf(a.state) - ORDER.indexOf(b.state) || Date.parse(a.since ?? '') - Date.parse(b.since ?? '') || Number(!a.since) - Number(!b.since));
}

export function tallyOf(data: Listing, goal: Card): Tally {
  const rows = rowsOf(data, goal), home = homeOf(data, goal), left = goal.work ? rows.length : home?.open ?? rows.length;
  const count = (state: State) => rows.filter(r => r.state === state).length;
  const stopped = count('stopped'), waiting = count('waiting'), undecided = goal.work ? count('undecided') : home?.undecided ?? 0;
  const ready = goal.work || !home ? count('ready') : Math.min(home.ready, Math.max(0, left - stopped - waiting - undecided));
  return { accepted: goal.met ?? home?.met ?? goal.pulse?.met ?? 0, left, stopped, undecided, waiting, ready, progress: Math.max(0, left - stopped - waiting - undecided - ready) };
}

export function week(goal: Card, now: number): number[] {
  const end = new Date(now).setHours(24, 0, 0, 0), days = Array<number>(7).fill(0);
  for (const { accepted } of goal.work ?? []) {
    const back = accepted ? Math.floor((end - Date.parse(accepted.at)) / DAY) : -1;
    if (back >= 0 && back < 7) days[6 - back]!++;
  }
  return days;
}

export interface Pickup { act: boolean; said: string; why: string; settings?: boolean }
export function pickup(seat: Workspace['seat'], ready: number): Pickup | null {
  if (!seat || (!ready && !seat.failing)) return null;
  const reason = seat.reason ?? '', skipped = { act: false, said: NOT_STARTING, why: SKIPPED, settings: true };
  if (!seat.enabled) return { act: false, said: 'New work does not start on its own', why: 'Automatic start is off in', settings: true };
  if (reason.startsWith(SKIPPED)) return skipped;
  const hold = HOLDS[reason.replace(/ \(at [^)]*\)$/, '')];
  if (!seat.failing) return hold ? { act: false, said: 'New work is paused', why: `${hold}.` } : null;
  const failure = { act: true, said: NOT_STARTING, why: reason || 'No reason was recorded.' };
  if (!reason.includes('No enabled worker CLI has both a usable quota and a matching login')) return failure;
  const found = (seat.machines ?? []).filter(m => m.fresh).flatMap(m => m.agents.map(a => ({ name: `${a.label} on ${m.host}`, stop: verdict(a, undefined)[0] }))).filter(a => a.stop !== 'not installed');
  const used = found.filter(a => a.stop !== 'skipped in Settings'), logins = used.filter(a => a.stop === 'login needed');
  if (found.length && !used.length) return skipped;
  if (used.length && used.every(a => a.stop === 'limit reached')) return { act: false, said: NOT_STARTING, why: 'Every worker CLI has reached its limit. Capacity shows when each one resets.' };
  if (logins.length && used.every(a => a.stop === 'login needed' || a.stop === 'limit reached')) return { act: true, said: NOT_STARTING, why: `Sign in to ${logins.map(a => a.name).join(' or ')}.` };
  return failure;
}
