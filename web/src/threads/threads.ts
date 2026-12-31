import { segment } from './repository.generated.ts';
import type { Basis, Journal, Task, TaskRevision } from '../journal/journal.ts';
import { safeLink, type ImageRef } from '../shared/basics.ts';
import { oneLine } from '../shared/messageText.ts';

export interface Session { id: string; engine: string; provider_session: string; label: string; name?: string; registered_at: string }
export type OutcomeLabel = 'Answered' | 'Work' | 'Declined' | 'Resolved' | 'No outcome yet';
export function outcomeLabel(kind: string): OutcomeLabel {
  return kind === 'answered' ? 'Answered' : kind === 'work' ? 'Work' : kind === 'declined' ? 'Declined' : kind === 'resolved' ? 'Resolved' : 'No outcome yet';
}
export function messageOutcomes(data: Pick<ThreadsState, 'message_outcomes'>, id: string) {
  return (data.message_outcomes ?? []).filter(o => o.source === id);
}
export function outcomeSummary(data: Pick<ThreadsState, 'message_outcomes'>, id: string) {
  const outcomes = messageOutcomes(data, id);
  return outcomes.length ? [...new Set(outcomes.map(o => outcomeLabel(o.kind)))].join(' · ') : outcomeLabel('none');
}
export function outcomeText(data: ThreadsState, kind: string, reference: string) {
  return kind === 'work' ? parentTitle(data, { kind: 'task', id: reference }) : kind === 'resolved' ? actorName(data, reference) : oneLine(data.comments.find(c => c.id === reference)?.body ?? reference);
}
export interface Source { session: string; event: string; snapshot: string }
export interface Comment { relay?: { conversation: string; event: string; revision: string; text: string }; sequence: number; id: string; thread: string; actor: string; body: string; recorded_at: string; source: Source; acknowledged_by: string[]; images: ImageRef[]; report: string | null; report_commit: string | null; landing_review?: boolean; main_at_write?: true; amended?: { id: string; at: string; digest: string; original: string; sequence?: number }; mark: 'uncovered' | 'recent' | 'covered'; preview?: boolean }
export const digestOf = (message: Comment) => message.amended?.digest ?? message.source.snapshot;
export type Target = { kind: 'task' | 'mission' | 'session'; id: string } | { kind: 'main' } | { kind: 'document'; id: string; reference: string; version: string; anchor: string | null };
export interface Coverage { last_message: string | null; count: number; digest: string }
export interface KnowledgeBasis { context_revision: number; coverage: Coverage; previous: string | null; task: { expected: Basis; report: string | null } | null; mission_revision: number | null }
export interface Thread { connected?: boolean; derived?: { task: string; take: { by: string; current: boolean } | null }[]; done?: boolean; latest_sequence?: number; id: string; target: Target; revision: number; generation: number; session: string | null; route_role: string | null; coverage: Coverage; basis: KnowledgeBasis; status: { state: string; label: string; needs_me: boolean; also_needs_me: boolean }; interpretation: { frame: string; current: boolean } | null }
export type Capability = 'create' | 'work' | 'manage' | 'assess' | 'publish' | 'stand_in';
export interface Grant { id: string; issuer: string; session: string; scope: { kind: 'company' } | { kind: 'target'; key: string }; capabilities: Capability[]; source: Source; reason: string; recorded_at: string; revoked_at: string | null; revocation_reason: string | null }
export interface Commission { id: string; role: 'main'; sessions: string[]; scope: Grant['scope']; capabilities: Capability[]; source: Source; reason: string; generation: number; session: string | null; revoked_at: string | null; revocation_reason: string | null }
export interface Frame { id: string; thread: string; actor: string; basis: KnowledgeBasis; title: string; summary: string; next: string; attention: 'owner' | 'main' | 'commander' | 'none'; links: Target[]; evidence: { reference: string; observation: string }[]; recorded_at: string }
/** A goal's pulse as the server derives it (Lean `pulseTurn`, `turnNext`, `turnSince`, `acceptedBefore`, `pulseShown`): accepted of all uncancelled tasks, a linked accepted result and, oldest first, whose turn each unfinished task is. */
export interface Holder { who: string | null; main: boolean; former: boolean }
/** A whiteboard of level 0 as the server draws it: its key is its address, and each conversation is on exactly one. */
export interface Whiteboard { key: string; kind: 'goal' | 'area' | 'other'; repository: string | null; title: string; threads: string[]; goals: string[]; readings: string[] }
export interface Question { body_preview?: boolean; recognition?: { key: string; actor: string; choice: string; rationale?: string; reviewed?: string[]; digest: string; recorded_at: string }; about?: { kind: 'wiki' | 'thread' | 'issue'; id: string }; id: string; thread: string; actor: string; basis: KnowledgeBasis; response_basis: KnowledgeBasis; body: string; options: string[]; respondent: string; affects: Target[]; supersedes: string | null; recorded_at: string; grounds?: string; grounds_html?: string; rule_changes_html?: string; rule_table?: boolean; images?: string[]; evidence_present?: boolean; answer: string | null; superseded_by: string | null; withdrawal?: { actor: string; reason: string; recorded_at: string }; current: boolean; state: 'withdrawn' | 'answered' | 'superseded' | 'stale' | 'waiting' | 'yours' }
export const askedOf = (question: Question, message?: Comment) => question.body_preview && message && !message.preview ? message.body : question.body;
export function hasGrounds(question: Question) {
  return !!question.grounds_html || !!question.evidence_present || !!question.images?.length;
}
/** A question waiting for the connected identity, as the server lists it: longest waiting first, with the goal it belongs to. */
export interface Decision { question: string; thread: string; goal: string | null; repository: string | null }
export interface OwedReply { goal_proposal?: { title: string; intent: string }; actor?: string; thread: string; comment: string; session: string; body: string; body_preview?: boolean; recorded_at: string }
/** A repository of the company: its record, and what the server reads of the checkout it keeps for it. */
export interface Repository { slug: string; remote: string | null; actor: string; reason: string; recorded_at: string; checkout: boolean; areas: { id: string; name: string }[] }
export interface Interpretation { id: string; kind: 'mission' | 'work'; thread: string; basis: KnowledgeBasis; object: string; actor: string; recorded_at: string; revision?: number; mission?: string; source?: Source; reason?: string }
export interface PromiseRecord { id: string; thread: string; actor: string; body: string; source: string; source_digest: string; deadline: string; recorded_at: string; status: 'open' | 'fulfilled' | 'withdrawn'; overdue: boolean; evidence: string | null; reason: string | null; resolution: string | null; outcome_kind: string | null; outcome_reference: string | null; outcome_phase: string | null; checkable: boolean; outcome_holds: boolean; notified_at: string | null; alert: boolean }
export interface Answered { id: string; version: number; digest: string; text: string; unseen: boolean }
export interface MessageOutcome { digest?: string; thread: string; source: string; kind: 'answered' | 'work' | 'declined' | 'resolved'; reference: string; reason: string | null }
/** The rows that a list of decisions and the menu of boards read. The full board carries them,
and so does the first read of a phone, which carries nothing else. */
export interface Labels { threads: { id: string; title: string; board?: string; task?: string }[]; tasks: { id: string; mission: string; title: string; open?: true }[] }
/** Written text its author has not sent, kept by the workspace for that author alone; posting `command` under `id` sends it. */
export interface Draft { id: string; revision: number; command: Record<string, unknown> & { operation: 'comment' | 'discuss'; body: string; thread?: string; target?: Target; images?: string[]; report?: string }; written_at: string; revised_at: string }
export interface ThreadsListing {
  labels?: Labels; actor: string; overlord?: string | null;
  goal_proposals?: Pick<OwedReply, 'thread' | 'comment' | 'session' | 'goal_proposal'>[]; owed_replies?: OwedReply[];
  sessions: Pick<Session, 'id' | 'label' | 'name'>[];
  questions: Question[]; decisions?: Decision[]; threads: Thread[];
  goals: { mission: string; repository: string; title: string; work?: { task: string; repository: string; label: string }[] }[];
  boards: { list: Whiteboard[]; no_area: { goals: number; threads: number } }; repositories: Repository[];
  frames: Pick<Frame, 'id' | 'title'>[];
  comments: Pick<Comment, 'thread' | 'body' | 'landing_review'>[];
  journal: { tasks: (Pick<Task, 'id' | 'mission'> & { revisions: Pick<TaskRevision, 'title'>[] })[]; missions: Journal['missions'] };
  wiki: { publications: Pick<Publication, 'id' | 'title' | 'state'>[] };
}
export interface ThreadsState extends ThreadsListing {
  amendment_cursors?: Record<string, string>; comment_cursors?: Record<string, string>;
  screen_pending?: boolean;
  message_state?: { thread: string; readers: { session: string; comments: string[]; amendments?: [string, number][] }[]; uncovered: string[]; recent: string[] };
  lacking?: ReadonlySet<string>; own_messages?: boolean; scope?: string; read_publications?: string[];
  files?: string | null; journal: Journal; sessions: Session[]; grants: Grant[]; commissions: Commission[]; frames: Frame[]; interpretations: Interpretation[]; comments: Comment[];
  links: { group: string; repository: string | null; title: string; text: string; board: string | null; page: string | null; path: string | null }[];
  wiki: { proposals: Proposal[]; publications: Publication[]; owed: OwedWiki[]; decisions_made?: DecisionMade[]; report_reviews?: ReportReview[] };
  promises?: PromiseRecord[]; message_outcomes?: MessageOutcome[]; drafts?: Draft[]; main_conversation?: string | null;
  recent?: { said: { answer?: Answered }[] };
}
export function fileLink(data: ThreadsState, reference: string, from: string): string | undefined {
  const [, path, line] = /^(\/.*?)(?::(\d+))?$/.exec(reference) ?? [];
  return safeLink(reference) ?? (data.files && path ? `${data.files}?file=${encodeURIComponent(path)}${line ? `&line=${line}` : ''}&from=${encodeURIComponent(from)}` : undefined);
}
/** The repository a whiteboard is drawn under; the board of everything else has none and belongs to the company. */
export const repositoryOf = (data: ThreadsListing, key: string): string => data.boards.list.find(b => b.key === key)?.repository ?? '';
const part = (value: string) => encodeURIComponent(value).replaceAll('%3A', ':');
/** The address of a repository, of a whiteboard under it, or of a conversation on the board: the company is the root. */
export const addressOf = (data: ThreadsListing, root: string, key: string, thread?: string) => root + [repositoryOf(data, key), key, thread ?? ''].filter(Boolean).map(part).join('/');
/** The address of a repository's own screen. */
export const repositoryAddress = (root: string, slug: string) => root + part(slug);
/** Where an old address's first segment leads: a registered repository, a board key, or neither. */
export const segmentOf = (data: ThreadsListing, first: string | undefined) => first === undefined ? 'missing' : segment(data.repositories.some(r => r.slug === first), first === 'other' || first.includes(':'));
export function targetKey(target: Target): string { return target.kind === 'main' ? 'main' : `${target.kind}:${target.id}`; }
export function inTerminal(thread: string): boolean { return thread.startsWith('terminal-thread-'); }
export function threadTitle(data: ThreadsListing, thread: Thread): string {
  const frame = frameOf(data, thread);
  if (frame) return frame.title;
  if (inTerminal(thread.id)) return 'In the terminal';
  if (thread.target.kind === 'task' && thread.target.id === thread.id) return parentTitle(data, thread.target);
  const first = data.comments.find(c => c.thread === thread.id && !isLandingRecord(c));
  if (first?.body) return oneLine(first.body, 95);
  const label = data.labels?.threads.find(t => t.id === thread.id)?.title;
  if (label) return oneLine(label);
  const target = thread.target;
  if (target.kind === 'task' || target.kind === 'mission') return parentTitle(data, target);
  if (target.kind === 'session') return actorName(data, target.id);
  return target.kind === 'main' ? 'Main role' : target.id;
}
export interface Critique { required: number; reason: string; exception: string | null }
export interface Disposition { finding: string; decision: string; reason: string; resolution: { reference: string; observation: string }[] }
export interface DispositionRecord { id: string; actor: string; recorded_at: string; dispositions: Disposition[] }
export interface RecordedReview { id: string; proposal: string; recorder: string; provenance: string; context: string; lens: string; verdict: 'pass' | 'block' | 'defer'; complete: boolean; available: boolean; unread: string; evidence: { reference: string; observation: string }[]; findings: { id: string; description: string; evidence: { reference: string; observation: string }[] }[]; dispositions: Disposition[]; disposition_history: DispositionRecord[]; commit: string | null; receipt: string | null }
/** The review status the server computed (Board.lean reviewStatus) for one report's own commit. */
export interface ReportReview { task: string; report: string; status: 'unknown' | 'pass' | 'overruled' | 'blocked'; receipt: string | null }
export interface DecisionMade { thread: string; question: string; question_body: string; answer: string; answer_body: string }
export interface OwedWiki { thread: string; task: string | null; owner: string; label: string; needs_new_proposal: boolean }
export interface Proposal { content_omitted?: boolean; html_omitted?: boolean; id: string; thread: string; basis: KnowledgeBasis | null; critique: Critique | null; author_context: string; actor: string; title: string; content: string; digest: string; recorded_at: string; progress: boolean; current: boolean; review_ready: boolean; status: string; critique_status: string; reviews_digest?: string; reviews?: RecordedReview[]; html: string; decisions: DecisionMade[] }
export interface Publication { id: string; thread: string; proposal: string; basis: KnowledgeBasis | null; authority: { kind: string; id?: string } | null; title: string; path: string; digest: string; publisher: string; prepared_at: string; progress: boolean; state: string; resolved_at: string | null; problem: string | null; head: boolean; current: boolean; status: string; observation: string; html: string | null; decisions?: DecisionMade[] }
/** A landing review record, marked by the workspace as one, is a record and not something said in the conversation. */
export const isLandingRecord = (comment: Pick<Comment, 'landing_review'>) => comment.landing_review != null;
export const isSystemNote = (comment: Pick<Comment, 'landing_review' | 'actor'>) => comment.actor === 'controller' || isLandingRecord(comment);
export function latestReport(data: ThreadsState, taskId: string) {
  const task = data.journal.tasks.find(t => t.id === taskId);
  return task?.reports.find(report => report.id === task.latest_report);
}
/** The one-line review status for a report's own commit, as the server computed it from the reviews
recorded with that commit (Board.lean reviewStatus); the client draws it and decides nothing. */
export function reviewLine(data: ThreadsState, report: { id: string; commit: string | null }): string {
  if (!report.commit) return 'Review: unknown · no commit';
  const short = report.commit.slice(0, 7);
  const found = data.wiki.report_reviews?.find(r => r.report === report.id);
  if (!found) return `Review: not loaded · ${short}`;
  if (found.status === 'unknown') return `Review: unknown · no credited review for ${short}`;
  if (found.status === 'blocked') return `Review: blocked · ${short}`;
  if (found.status === 'overruled') return `Review: block overruled · ${found.receipt}`;
  return `Review: pass · ${found.receipt}`;
}
export function frameOf<D extends ThreadsListing>(data: D, thread: Thread): D['frames'][number] | undefined { return data.frames.find(f => f.id === thread.interpretation?.frame); }
export function actorName(data: Pick<ThreadsListing, 'sessions'>, actor: string | null): string { const session = data.sessions.find(s => s.id === actor); return actor === 'commander' ? 'You' : session?.name ?? session?.label ?? actor ?? 'No owner'; }
export function holderName(data: Pick<ThreadsListing, 'sessions'>, turn: Holder): string {
  const name = actorName(data, turn.who);
  return turn.main ? 'main' : turn.former && name !== 'former main' ? `${name} (former main)` : name;
}
export function parentTitle(data: ThreadsListing, target: Target): string {
  if (target.kind === 'main') return 'Main';
  if (target.kind === 'mission') return data.goals.find(g => g.mission === target.id)?.title ?? target.id;
  if (target.kind === 'task') return data.journal.tasks.find(t => t.id === target.id)?.revisions.at(-1)?.title ?? data.labels?.tasks.find(t => t.id === target.id)?.title ?? target.id;
  if (target.kind === 'session') return actorName(data, target.id);
  return target.id;
}
/** The key of the whiteboard a conversation is on. */
export const placeOf = (data: ThreadsListing, thread: Thread) => data.boards.list.find(b => b.threads.includes(thread.id))?.key ?? 'other';
/** The key of the whiteboard that draws a target: a goal's, or the one for everything else. */
export function keyOfTarget(data: ThreadsListing, target: Target): string {
  const mission = target.kind === 'mission' ? target.id : target.kind === 'task' ? (data.journal.tasks.find(t => t.id === target.id) ?? data.labels?.tasks.find(t => t.id === target.id))?.mission : undefined;
  return mission && data.boards.list.some(b => b.key === `mission:${mission}`) ? `mission:${mission}` : 'other';
}
// The first read of a phone carries goals without their work; a conversation then stays with its board.
export const workOf = (data: ThreadsListing, task: string) => data.goals.flatMap(g => g.work ?? []).find(w => w.task === task);
/** The product a conversation's rows count toward: the one its task runs in (Lean `placeIn`), else its board's; none for the company's own board. */
export function productOfThread(data: ThreadsListing, thread: string): string | null {
  const found = data.threads.find(t => t.id === thread);
  if (!found) return null;
  const work = found.target.kind === 'task' ? workOf(data, found.target.id) : undefined;
  return work ? work.repository : repositoryOf(data, placeOf(data, found)) || null;
}
