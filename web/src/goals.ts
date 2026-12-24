import { oneLine } from './messageText.ts';
import { holderName, isSettled, parentTitle, clock, type Goal, type HomeBlock, type Listing, type Pulse, type Workspace } from './workspace.ts';

export type State = 'stopped' | 'undecided' | 'waiting' | 'progress' | 'ready';
export type Card = Listing['goals'][number] & Partial<Pick<Goal, 'work' | 'met' | 'dropped'>>;
export type Tally = Record<State | 'accepted' | 'left', number>;
export interface Row { task: string; title: string; repository: string; thread: string | null; state: State; word: string; reason: string; who: string; holder: string | null; former: boolean; since: string | null; dated: string }

const DAY = 86_400_000, NOT_STARTING = 'New work is not starting', SKIPPED = 'Every worker CLI is skipped on this machine in';
const BLOCKS: Record<HomeBlock['state'], [State, string]> = { stopped: ['stopped', 'Stopped'], verify_failed: ['stopped', 'Not verified'], queue_blocked: ['stopped', 'Not landing'], unknown: ['progress', 'Unknown'], waiting: ['waiting', 'Waiting'], on_hold: ['waiting', 'On hold'], queued: ['waiting', 'In queue'], paused: ['ready', 'Ready'], unread: ['ready', 'Ready'] };
export const STATES: [State, string][] = [['stopped', 'Stopped'], ['undecided', 'Undecided'], ['progress', 'In progress'], ['ready', 'Ready'], ['waiting', 'Waiting']];
const ORDER: State[] = ['stopped', 'undecided', 'waiting', 'progress', 'ready'];
const HOLDS: Record<string, string> = { landing: 'finished reports land first', slots_full: 'every worker slot is in use', overloaded: 'this machine is overloaded', ready_blocked: 'a question, a hold, its owner or its goal keeps each ready task from starting', ready_held: 'each ready task is taken, on hold or has no conversation' };
const DATED: Record<string, [string, string[]]> = { report: ['reported ', ['Waiting', 'In queue', 'Not verified']], sortie: ['taken ', ['Taken']], reopened: ['ready ', ['Ready']] };

export const homeOf = (data: Listing, goal: Card) => data.home?.goals.find(g => g.mission === goal.mission);

export function cardsOf(data: Listing, repo: string): Card[] {
  const known = new Set(data.repositories.map(r => r.slug)), areas = data.boards.list.filter(b => b.kind === 'area');
  const place = (goal: Card) => { const at = areas.findIndex(a => a.goals.includes(goal.mission)); return at < 0 ? areas.length : at; };
  return data.goals.filter((goal: Card) => (!repo || goal.repository === repo) && (goal.work ? !isSettled(goal as Goal) || !known.has(goal.repository) : goal.pulse))
    .toSorted((a, b) => place(a) - place(b));
}

export const named = (data: Listing, reason: string) => oneLine(reason.replace(/\bws-[a-z0-9-]*[a-z0-9]/g, id => {
  const title = parentTitle(data, { kind: 'task', id });
  return title === id ? id : `“${title.length > 24 ? `${title.slice(0, 24).trimEnd()}…` : title}”`;
}));

type Work = Goal['work'][number];
export function stateOf(block?: HomeBlock, work?: Pick<Work, 'undecided' | 'phase'>, turn?: Pick<Pulse['turns'][number], 'next'>): [State, string] {
  if (work?.undecided) return ['undecided', 'Undecided'];
  if (block) return BLOCKS[block.state] ?? BLOCKS.unknown;
  if (work?.phase === 'reported' || turn?.next === 'assess') return ['waiting', 'Waiting'];
  return work?.phase === 'running' || turn?.next === 'work' ? ['progress', 'Taken'] : ['ready', 'Ready'];
}

export const taskState = (data: Listing, work: Pick<Work, 'undecided' | 'phase'> & { task: string }) => stateOf(data.home?.blocked.find(b => b.task === work.task), work, data.goals.flatMap(g => g.pulse?.turns ?? []).find(t => t.task === work.task));

export function rowsOf(data: Listing, goal: Card, repo = ''): Row[] {
  const byTask = <T extends { task: string }>(rows: T[] = []) => new Map(rows.map(row => [row.task, row]));
  const blocks = byTask(data.home?.blocked.filter(b => b.mission === goal.mission)), turns = byTask(goal.pulse?.turns);
  const works = byTask(goal.work?.filter(w => w.phase !== 'accepted' && w.phase !== 'cancelled'));
  return (goal.work ? [...works.keys()] : [...new Set([...blocks.keys(), ...turns.keys()])]).map((task): Row => {
    const work = works.get(task), turn = turns.get(task), block = blocks.get(task);
    const [state, word] = stateOf(block, work, turn);
    const open = state === 'ready' && !block, any = open && (turn?.pickup ?? work?.resumes_by?.kind === 'member');
    const holder = state === 'ready' ? undefined : turn ?? block ?? work?.holder, from = [block, turn, work].find(r => r?.dated_by), [dated, natural] = DATED[from?.dated_by ?? ''] ?? ['', []], whole = block?.reason.endsWith('…') && work?.why?.startsWith(block.reason.slice(0, -1)) ? work.why : block?.reason;
    const asked = state === 'undecided' && holder?.who === data.actor ? data.questions.find(q => q.current && !q.answer && q.respondent === data.actor && (q.thread === task || q.affects.some(a => a.kind === 'task' && a.id === task))) : undefined;
    const listed = !!asked && !!data.decisions?.some(d => d.question === asked.id && (!repo || d.repository === repo));
    return {
      task, state, word, title: oneLine((work ?? turn ?? block)!.title), repository: work?.repository ?? turn?.repository ?? goal.repository,
      thread: asked?.thread ?? turn?.thread ?? block?.thread ?? (data.threads.some(t => t.id === task) ? task : null),
      reason: block?.state === 'paused' ? NOT_STARTING : state === 'undecided' ? listed ? 'Asked under Decisions' : work?.why ?? (asked ? 'Waits for your answer' : 'Waits for an answer') : named(data, whole ?? turn?.step ?? (open ? work?.why : state === 'waiting' ? work?.standing : '') ?? ''),
      who: any ? 'Any member' : holder?.who ? holderName(data, holder) : '', holder: holder?.who ?? null, former: !!holder?.former,
      since: block?.stopped ?? from?.since ?? turn?.since ?? block?.since ?? work?.since ?? null, dated: block?.stopped || natural.includes(word) ? '' : dated,
    };
  }).toSorted((a, b) => ORDER.indexOf(a.state) - ORDER.indexOf(b.state) || Number(!!a.dated) - Number(!!b.dated) || Date.parse(a.since ?? '') - Date.parse(b.since ?? '') || Number(!a.since) - Number(!b.since));
}

export function tallyOf(data: Listing, goal: Card): Tally {
  const rows = rowsOf(data, goal), home = homeOf(data, goal), left = goal.work ? rows.length : home?.open ?? rows.length;
  const count = (state: State) => rows.filter(r => r.state === state).length;
  const stopped = count('stopped'), broken = rows.filter(r => r.word === BLOCKS.verify_failed[1] || r.word === BLOCKS.queue_blocked[1]).length, waiting = goal.work || !home ? count('waiting') : home.waiting + home.held + home.queued + home.reported - broken, undecided = goal.work ? count('undecided') : home?.undecided ?? 0;
  const ready = goal.work || !home ? count('ready') : Math.min(home.ready, Math.max(0, left - stopped - waiting - undecided));
  return { accepted: goal.met ?? home?.met ?? goal.pulse?.met ?? 0, left, stopped, undecided, waiting, ready, progress: Math.max(0, left - stopped - waiting - undecided - ready) };
}

export function week(goal: Card, now: number): number[] {
  const day = (at: number | string) => new Date(at).setHours(0, 0, 0, 0), today = day(now), days = Array<number>(7).fill(0);
  for (const { accepted } of goal.work ?? []) {
    const back = accepted ? Math.round((today - day(accepted.at)) / DAY) : -1;
    if (back >= 0 && back < 7) days[6 - back]!++;
  }
  return days;
}

const causeOf = (reason: string) => reason.replace(/^start_failed: (every task after: )?/, '').replace(/backoff until (\S+) (\S+) UTC · (every task after: )?/g, (_, day, at) => `Next try ${clock(`${day}T${at}Z`)}: `);
const OUTCOMES: Record<string, string> = { ...HOLDS, no_work: 'no task was ready', already_held: 'nothing new to start', tick_busy: 'the check before it was still running', no_main: 'no company lead was connected' };
export function lastChecked(seat: NonNullable<Workspace['seat']>): string {
  const reason = seat.reason ?? '', [, said, day, at, slots] = /^(.*) \(at (\d{4}-\S+) (\S+) UTC\)(.*)$/s.exec(reason) ?? [];
  if (said === undefined) return reason.startsWith('needs ') ? `Cannot check: ${reason}` : `No check is recorded. ${reason}`.trim();
  return `Last checked ${clock(`${day}T${at}Z`)}: ${OUTCOMES[said.replace(/: .*$/s, '')] ?? causeOf(said).replace(/^starting \S+$/, 'a worker was started')}${slots}`;
}
export interface Pickup { act: boolean; said: string; why: string; settings?: string }
export function pickup(seat: Workspace['seat'], ready: number): Pickup | null {
  const reason = seat?.reason ?? '', slots = reason.match(/Slot \d+ failed its last preparation/g)?.join('. ') ?? '';
  if (!seat || (!ready && !seat.failing && !slots)) return null;
  if (!seat.enabled) return { act: false, said: 'New work does not start on its own', why: 'Automatic start is off in', settings: slots };
  if (reason.startsWith(SKIPPED)) return { act: false, said: NOT_STARTING, why: SKIPPED, settings: slots };
  const cause = causeOf(reason).replace(/ \(at (\S+) (\S+) UTC\)/, (_, day, at) => `, last checked ${clock(`${day}T${at}Z`)}`);
  if (seat.failing === 'task') return { act: false, said: 'Some ready work did not start', why: cause };
  if (seat.failing) return { act: seat.failing === 'act', said: `${NOT_STARTING}${seat.failing === 'act' ? ' until someone acts' : ', it tries again on its own'}`, why: cause.replace(/^ws-\S+: /, '') || 'No reason was recorded.' };
  const code = reason.replace(/(^Slot | \(at |\. Slot ).*$/, ''), hold = HOLDS[code.replace(/: .*$/, '')];
  return hold ? { act: false, said: 'New work is paused', why: `${hold}. ${slots}`.trim() } : slots ? { act: false, said: 'A worker slot is not ready', why: slots } : !ready || !code || /^(no_work|tick_busy|starting ws-\S+)$/.test(code) ? null : { act: false, said: 'Ready work is not starting', why: reason };
}
