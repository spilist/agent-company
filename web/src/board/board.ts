import { settled } from './board.generated.ts';
import type { DeliveryState } from '../delivery/input-status.ts';
import type { GoalOutcome } from '../journal/outcome.ts';
import { firstLine } from '../shared/messageText.ts';
import { actorName, isSystemNote, type Answered, type Holder, type Target, type Thread, type ThreadsListing, type Whiteboard } from '../threads/threads.ts';

export interface Pulse {
  pending_answers?: { who: string; thread: string; question: string }[];
  met: number; total: number; more: number; latest_known: boolean;
  last: { task: string; title: string; thread: string | null; at: string | null; by: string | null } | null;
  turns: (Holder & { task: string; title: string; repository: string; thread: string | null; turn: 'judge' | 'worker' | 'pickup'; next: 'assess' | 'resume' | 'work' | 'take' | 'queue' | 'hold'; step?: string; pickup?: boolean; why: string | null; since: string | null; dated_by: 'report' | 'sortie' | 'reopened' })[];
}
export interface Goal { mission: string; repository: string; title: string; closed: boolean; outcome?: GoalOutcome | null; awaiting_outcome?: boolean; work_key?: string; met: number; dropped: number; untouched: boolean; pulse?: Pulse; work: { task: string; repository: string; title: string; judge: string; phase: string; label: string; standing: string; queued?: boolean; held?: boolean; undecided: boolean; conditions: { text: string; text_preview?: boolean; square: Square }[]; accepted?: { at: string; by: string }; since?: string; dated_by?: string; asked?: { who: string; thread: string; question: string }; why?: string; resumes_by?: { kind: 'member' | 'main' | 'task' }; holder?: Holder }[] }
/** The installed build of this store, stated apart from acceptance; `confirmed` when its measured start matches it. */
export interface Installed { rev: string; confirmed: boolean }
export type Square = 'met' | 'unmet' | 'undecided' | 'dropped';
export interface Board { key: string; target: Target; title: string; threads: Thread[] }
export interface Said { id: string; thread: string; at: string; text: string; done?: boolean; about?: string; relayed?: string; answer?: Answered; owner?: string; promises?: string[]; work?: { task: string; phase: string; undecided: boolean }[] }
export interface Recent { said: Said[] }
export interface Schedule { device: string; interval_seconds: number; next_due_at: string; last_started_at: string | null; last_finished_at: string | null; status: 'waiting' | 'uncertain'; last_result: string | null }
export type BoardWait =
  | { kind: 'needs'; thread: string; session: string | null }
  | { kind: 'work'; thread: string | null; session: string | null; mission: string; task: string; title: string; phase: 'reported' | 'waiting'; standing: string; queued?: boolean; held?: boolean; since?: string | null; why?: string | null };
interface InstallSample {
  rev: string; at: number; ms: number; local_ms?: number;
  ci?: { pr: number; run: number; queue_seconds: number; run_seconds: number };
}
export interface HomePromise { id: string; thread: string; actor: string; body: string; deadline: string; overdue: boolean }
export interface HomeResult { mission: string; task: string; title: string; thread: string | null; at: string | null; by: string | null }
export interface CheckHold { reason?: string; by?: string; question?: string; respondent?: string; answer?: string; state?: string; thread?: string }
export interface CheckMove { id: string; thread: string; by: string; at: string }
export interface CheckItem { task: string; state: string; since?: string; next?: string; hold?: CheckHold; comment?: CheckMove; changed?: boolean }
export interface GoalCheck { state: 'changed' | 'uncertain' | 'unobserved' | 'stale' | 'stalled' | 'unconfirmed' | 'watching' | 'paused' | 'waiting' | 'recovered' | 'clear'; at: string | null; changed_open?: number; stalled: number; unrouted: number; paused: number; unconfirmed: number; recovered: number; silent: number; items: CheckItem[] }
export interface HomeGoal { mission: string; repository: string; title: string; closed: boolean; outcome?: GoalOutcome | null; awaiting_outcome?: boolean; met: number; total: number; last: HomeResult | null; latest_known: boolean; open: number; working: number; ready: number; reported: number; waiting: number; held: number; queued: number; undecided?: number; check?: GoalCheck }
export interface HomeBlock extends Holder { mission: string; task: string; title: string; thread: string | null; state: 'on_hold' | 'queued' | 'waiting' | 'verify_failed' | 'queue_blocked' | 'stopped' | 'unknown' | 'unread'; reason: string; since: string | null; dated_by?: string; stopped?: string }
export interface HomeMainReceiver { session: string; receiver: string; label: string; detail: string; action: string; pending: number; observed_at: string }
export interface HomeStalled { main_missing: boolean; main_receiver?: HomeMainReceiver | null; wip_full: boolean; wip_open: number; wip_limit: number; conditions_attention: number; conditions_unknown: number; conditions_board: string | null; attention?: string[] }
export interface Home { promises: HomePromise[]; goals: HomeGoal[]; blocked: HomeBlock[]; stalled: HomeStalled; machines?: string[]; requests?: string[]; requests_more?: number; external_pulls?: { state: 'ok' | 'unknown'; pulls: { number: number; author: string; title: string }[] } }
export interface Condition { session: string; subject: string; level: 'ok' | 'attention' | 'unknown'; reported: 'ok' | 'attention' | 'unknown'; stale: boolean; summary: string; since: string; observed_at?: string; valid_seconds: number; occurrence?: { id: number; kind: 'condition' | 'outage'; cause: 'attention' | 'unknown'; began_at: string; placement: 'owner' | 'main' | 'waiting'; state: string; told: string | null } | null }
/** The last thing said in a conversation: who, when and the first line, so it is known without opening it. */
export function lastWords(data: BoardState, thread: Thread): { who: string; at: string; line: string } | undefined {
  const last = data.comments.filter(c => c.thread === thread.id && !isSystemNote(c)).at(-1);
  const closed = last && data.questions.find(q => q.id === last.id)?.withdrawal;
  if (closed) return { who: actorName(data, closed.actor), at: closed.recorded_at, line: `Withdrawn · ${closed.reason.trim().split('\n')[0]}` };
  return last && { who: actorName(data, last.actor), at: last.recorded_at, line: firstLine(last.body) };
}
export interface BoardListing extends ThreadsListing {
  home?: Home; recent?: Recent; installed?: Installed | null;
  /** Every goal by name; a goal still on the goal overview also carries its pulse. */
  goals: (Pick<Goal, 'mission' | 'repository' | 'title' | 'closed' | 'outcome' | 'awaiting_outcome' | 'work_key'> & { pulse?: Pulse })[];
}
export interface BoardState extends DeliveryState {
  home?: Home; recent?: Recent; installed?: Installed | null; goals: Goal[];
  waiting?: BoardWait[]; conditions?: Condition[]; schedules?: Schedule[];
  perf?: { history?: InstallSample[]; level: 'ok' | 'attention' | 'unknown'; summary: string; rev: string | null; ms: number | null; prev_ms: number | null; ratio: number | null; stale: boolean };
  wip: { max_open_goals: number; open_goals: number; full: boolean };
  retro: { time_kst: string; period_hours: number; latest: { id: string; thread: string; window_start: string; window_end: string; next_proposal: string } | null };
}
/** Whether a goal has left the goal overview: closed with none of its work undecided (Lean `settled`). */
export const isSettled = (goal: Goal) => settled(goal.closed, goal.work.some(w => w.undecided));
export function areaGoals(data: BoardState, board: Whiteboard) {
  const members = data.goals.filter(goal => board.goals.includes(goal.mission));
  return { open: members.filter(goal => !goal.closed), closed: members.filter(goal => goal.closed) };
}
/** What a post-it written on a whiteboard is about: its goal, or main; an area has no target. */
export const targetOf = (board: Whiteboard): Target | null => board.kind === 'goal' ? { kind: 'mission', id: board.key.slice('mission:'.length) } : board.kind === 'other' ? { kind: 'main' } : null;
export function boardOf(data: BoardState, key: string): Board | undefined {
  const found = data.boards.list.find(b => b.key === key); const target = found && targetOf(found);
  const keep = (id: string) => key !== 'other' || !id.startsWith('terminal-word-') || data.threads.some(t => t.id === id && (t.status.needs_me || t.status.also_needs_me || t.interpretation)) || data.questions.some(q => q.thread === id && q.current && q.answer === null) || data.wiki.publications.some(p => p.thread === id);
  return found && target ? { key, target, title: found.title, threads: found.threads.filter(keep).flatMap(id => data.threads.filter(t => t.id === id)) } : undefined;
}
