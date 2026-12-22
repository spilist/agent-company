import { echo, keyAction } from './compose.generated.ts';
import { segment } from './repository.generated.ts';
import { settled } from './board.generated.ts';
import type { Basis, Journal, Task, TaskRevision } from './journal.ts';
import { mergeQuestion, mergeWikiRow } from './screenMerge.ts';

export const workspaceAccessKey = 'ac.workspace.access';

export interface Session { id: string; engine: string; provider_session: string; label: string; registered_at: string }
export interface ImageRef { id: string; mime: string; size: number; client_release?: string }
export type OutcomeLabel = 'Answered' | 'Work' | 'Declined' | 'Resolved' | 'No outcome yet';
export function outcomeLabel(kind: string): OutcomeLabel {
  return kind === 'answered' ? 'Answered' : kind === 'work' ? 'Work' : kind === 'declined' ? 'Declined' : kind === 'resolved' ? 'Resolved' : 'No outcome yet';
}
export function messageOutcomes(data: Pick<Workspace, 'message_outcomes'>, id: string) {
  return (data.message_outcomes ?? []).filter(o => o.source === id);
}
export function outcomeApplies(comment: Pick<Comment, 'amended' | 'source'>, outcome: Pick<MessageOutcome, 'digest'>) {
  const current = comment.amended?.digest ?? comment.source.snapshot;
  return outcome.digest ? outcome.digest === current : !comment.amended;
}
export function currentOutcomes(data: Pick<Workspace, 'message_outcomes' | 'comments'>, id: string) {
  const message = data.comments.find(c => c.id === id);
  return messageOutcomes(data, id).filter(o => !o.unassigned && message && outcomeApplies(message, o));
}
export function outcomeSummary(data: Pick<Workspace, 'message_outcomes' | 'comments'>, id: string) {
  const outcomes = currentOutcomes(data, id);
  return outcomes.length ? [...new Set(outcomes.map(o => outcomeLabel(o.kind)))].join(' · ') : outcomeLabel('none');
}
export function threadReplies(data: Workspace, comments: Comment[]) {
  const sources = comments.filter(c => c.actor === 'commander');
  const byId = new Map(comments.map(c => [c.id, c]));
  const links = new Map<string, MessageOutcome[]>();
  for (const outcome of data.message_outcomes ?? []) {
    if (outcome.thread !== comments[0]?.thread || (outcome.kind !== 'answered' && outcome.kind !== 'declined')) continue;
    links.set(outcome.reference, [...(links.get(outcome.reference) ?? []), outcome]);
  }
  const previews = new Map<string, Comment>();
  const earlier = new Set<string>();
  for (const reply of comments) {
    if (reply.actor === 'commander' || reply.actor === 'controller' || isLandingRecord(reply)) continue;
    const targets = links.get(reply.id);
    if (targets) {
      for (const target of targets) {
        const source = byId.get(target.source);
        // A preview can lack the source, which says nothing about its text.
        if (!source) continue;
        if (!outcomeApplies(source, target)) earlier.add(reply.id);
        else if (source.actor === 'commander' && reply.responder_comment) previews.set(source.id, reply);
      }
    } else if (reply.in_reply_to) {
      const source = byId.get(reply.in_reply_to);
      if (source && !outcomeApplies(source, { digest: reply.reply_digest ?? null })) earlier.add(reply.id);
    } else if (reply.responder_comment) {
      const source = sources[0];
      if (!source || source.sequence >= reply.sequence) continue;
      if (sources.length === 1 && !source.amended) {
        if (!previews.has(source.id)) previews.set(source.id, reply);
      } else if (sources.some(c => c.sequence < reply.sequence && c.amended)) earlier.add(reply.id);
    }
  }
  return { previews, earlier };
}
export function outcomeText(data: Workspace, kind: string, reference: string) {
  return kind === 'work' ? data.journal.tasks.find(t => t.id === reference)?.revisions.at(-1)?.title ?? reference : kind === 'resolved' ? actorName(data, reference) : data.comments.find(c => c.id === reference)?.body ?? reference;
}
export const isControllerNotice = (comment: Pick<Comment, 'actor' | 'id'>) => comment.actor === 'controller' && (comment.id.startsWith('premortem-') || comment.id.startsWith('duty-occurrence-'));
export const attachments = (images: ImageRef[]) => images.length ? {
  images: images.map(i => i.id),
  image_releases: images.map(i => i.client_release ?? null),
} : {};
export interface Source { session: string; event: string; snapshot: string }
export interface Comment { relay?: { conversation: string; event: string; revision: string; text: string }; sequence: number; id: string; thread: string; actor: string; body: string; recorded_at: string; source: Source; acknowledged_by: string[]; images: ImageRef[]; report: string | null; report_commit: string | null; landing_review?: boolean; main_at_write?: true; responder_comment?: true; amended?: { id: string; at: string; digest: string; original: string; sequence?: number }; in_reply_to?: string; reply_digest?: string; mark: 'uncovered' | 'recent' | 'covered'; preview?: boolean }
export type Target = { kind: 'task' | 'mission' | 'session'; id: string } | { kind: 'main' } | { kind: 'document'; id: string; reference: string; version: string; anchor: string | null };
export interface Coverage { last_message: string | null; count: number; digest: string }
export interface KnowledgeBasis { context_revision: number; coverage: Coverage; previous: string | null; task: { expected: Basis; report: string | null } | null; mission_revision: number | null }
export interface Thread { done?: boolean; fold_revision?: number; opened_by_commander?: boolean; finished?: boolean; commander_share?: boolean; id: string; target: Target; revision: number; generation: number; session: string | null; route_role: string | null; coverage: Coverage; basis: KnowledgeBasis; status: { state: string; label: string; needs_me: boolean; also_needs_me: boolean }; interpretation: { frame: string; current: boolean } | null }
export type Capability = 'create' | 'work' | 'manage' | 'assess' | 'publish';
export interface Grant { id: string; issuer: string; session: string; scope: { kind: 'company' } | { kind: 'target'; key: string }; capabilities: Capability[]; source: Source; reason: string; recorded_at: string; revoked_at: string | null; revocation_reason: string | null }
export interface Commission { id: string; role: 'main'; sessions: string[]; scope: Grant['scope']; capabilities: Capability[]; source: Source; reason: string; generation: number; session: string | null; revoked_at: string | null; revocation_reason: string | null }
export interface Frame { id: string; thread: string; actor: string; basis: KnowledgeBasis; title: string; summary: string; next: string; attention: 'owner' | 'main' | 'commander' | 'none'; links: Target[]; evidence: { reference: string; observation: string }[]; recorded_at: string }
/** A goal's pulse as the server derives it (Lean `pulseTurn`, `turnNext`, `turnSince`, `acceptedBefore`, `pulseShown`): accepted of all uncancelled tasks, a linked accepted result and, oldest first, whose turn each unfinished task is. */
export interface Pulse {
  pending_answers?: { who: string; thread: string; question: string }[];
  met: number; total: number; more: number; latest_known: boolean;
  last: { task: string; title: string; thread: string | null; at: string | null; by: string | null } | null;
  turns: { task: string; title: string; repository: string; thread: string | null; turn: 'judge' | 'worker' | 'pickup'; who: string | null; main: boolean; former: boolean; next: 'assess' | 'resume' | 'work' | 'take' | 'queue' | 'hold'; step?: string; why: string | null; since: string | null; dated_by: 'report' | 'sortie' | 'reopened' }[];
}
export interface Goal { mission: string; repository: string; title: string; closed: boolean; met: number; dropped: number; untouched: boolean; pulse?: Pulse; work: { task: string; repository: string; title: string; judge: string; phase: string; label: string; standing: string; queued?: boolean; held?: boolean; undecided: boolean; conditions: { text: string; square: Square }[]; accepted?: { at: string; by: string }; since?: string; why?: string }[] }
/** The installed build of this store, stated apart from acceptance; `confirmed` when its measured start matches it. */
export interface Installed { rev: string; confirmed: boolean }
export type Square = 'met' | 'unmet' | 'undecided' | 'dropped';
/** A whiteboard of level 0 as the server draws it: its key is its address, and each conversation is on exactly one. */
export interface Whiteboard { key: string; kind: 'goal' | 'area' | 'other'; repository: string | null; title: string; threads: string[]; goals: string[]; readings: string[] }
export interface Question { recognition?: { key: string; actor: string; choice: string; rationale?: string; reviewed?: string[]; digest: string; recorded_at: string }; about?: { kind: 'wiki' | 'thread' | 'issue'; id: string }; id: string; thread: string; actor: string; basis: KnowledgeBasis; response_basis: KnowledgeBasis; body: string; body_html?: string; options: string[]; respondent: string; affects: Target[]; supersedes: string | null; recorded_at: string; grounds?: string; grounds_html?: string; images?: string[]; evidence_present?: boolean; answer: string | null; superseded_by: string | null; withdrawal?: { actor: string; reason: string; recorded_at: string }; current: boolean; state: 'withdrawn' | 'answered' | 'superseded' | 'stale' | 'waiting' | 'yours' }
export function hasGrounds(question: Question) {
  return !!question.grounds_html || !!question.evidence_present || !!question.images?.length;
}
/** A question waiting for the connected identity, as the server lists it: longest waiting first, with the goal it belongs to. */
export interface Decision { question: string; thread: string; goal: string | null; repository: string | null }
export interface OwedReply { goal_proposal?: { title: string; intent: string }; actor?: string; thread: string; comment: string; session: string; body: string; recorded_at: string }
/** A repository of the company: its record, and what the server reads of the checkout it keeps for it. */
export interface ReleaseTarget {
  key: string; host: string; executor: string; settings: Record<string, boolean>;
  status: 'idle' | 'requested' | 'uncertain' | 'confirmed' | 'different';
  release: string | null; revision: string | null; observed: string | null; updated_at: string;
}
export interface Repository { release_targets?: Record<string, ReleaseTarget>; slug: string; remote: string | null; actor: string; reason: string; recorded_at: string; checkout: boolean; areas: { id: string; name: string }[] }
export interface Interpretation { id: string; kind: 'mission' | 'work'; thread: string; basis: KnowledgeBasis; object: string; actor: string; recorded_at: string; revision?: number; mission?: string; source?: Source; reason?: string }
export interface Board { key: string; target: Target; title: string; threads: Thread[] }
export interface PromiseRecord { id: string; thread: string; actor: string; body: string; source: string; source_digest: string; deadline: string; recorded_at: string; status: 'open' | 'fulfilled' | 'withdrawn'; overdue: boolean; evidence: string | null; reason: string | null; outcome_kind: string | null; outcome_reference: string | null; outcome_phase: string | null; checkable: boolean; outcome_holds: boolean; notified_at: string | null; alert: boolean }
export interface TerminalOutcome { kind: 'work' | 'commissioned' | 'authority' | 'mission_citation' | 'request_reference' | 'prior_reference'; reference: string; revision: number | null; title: string | null; snapshot: string; verified: boolean | null }
export interface TerminalStatement { session: string; event: string; recorded_at: string; text: string; outcomes: TerminalOutcome[] }
export interface TerminalReach { session: string; read_through: string | null; captured_later: number | null; log: 'matches' | 'changed' | 'unverified' | 'unlocated' }
export interface TerminalSpeech { statements: TerminalStatement[]; read_through: string | null; sessions: TerminalReach[]; captured_later: number | null; unread: string[] }
export interface MessageOutcome { unassigned?: true; digest?: string | null; thread: string; source: string; kind: 'answered' | 'work' | 'declined' | 'resolved'; reference: string; reason: string | null }
export interface PartitionSpan { start: number; end: number; kind: 'unknown' | 'work' | 'answered' | 'declined' | 'promise'; reference: string | null; reason: string | null }
export interface Partition { id: string; source: string; actor: string; current: boolean; spans: PartitionSpan[] }
export interface TerminalOpening { key: string; thread: string; actor: string; recorded_at: string; status: 'opened' | 'uncertain'; host: string | null; pane: string | null }
export interface Schedule { device: string; interval_seconds: number; next_due_at: string; last_started_at: string | null; last_finished_at: string | null; status: 'waiting' | 'uncertain'; last_result: string | null }
export interface Stats {
  observed_at: string;
  tasks: { task: string; title: string; sorties: { sortie: string; owner: string; claimed_at: string; reports: string[]; ended_by: string | null; reported_at: string | null; seconds: number | null }[]; delivered: number; waiting: number; uncertain: number; without_report: number; wasted: number; partial_reports: null }[];
  gaps: { task: string; from_report: string; to_sortie: string; seconds: number | null }[];
  totals: { tasks: number; sorties: number; delivered: number; waiting: number; uncertain: number; without_report: number; wasted: number; partial_reports: null; wait_gaps: number };
  week: WaitWeek | null;
  tokens: string | null;
}
export interface WaitHeld { commander: number; main: number; released: number; unattributed: number }
/** The last seven days of waiting: each wait from entering waiting to the receipt that ended it, attributed only by question records. */
export interface WaitWeek {
  from: string; to: string;
  resumed: { count: number; seconds: number }; ended: { count: number; seconds: number }; open: { count: number; seconds: number };
  held: WaitHeld;
  waits: { task: string; report: string; waited_at: string; end: 'running' | 'reported' | 'accepted' | 'cancelled' | 'open'; ended_at: string | null; ended_by: string | null; seconds: number; held: WaitHeld }[];
}
export interface MachineWork { task: string; report: string; reported_at: string; seat_start: boolean | null }
export interface Machine {
  host: string; local: boolean; checked_at: number | null; fresh: boolean;
  facts?: { observed_at: number; fresh: boolean; mobility: 'portable' | 'fixed' | 'unknown'; power: 'ac' | 'battery' | null; charging: boolean | null; intent: 'absent' | 'applied' | 'ignored'; server: boolean | null } | null;
  agents: { name: string; label: string; profile: 'recognized' | 'login_required' | 'missing' | 'unverified' | 'go_login' | 'unresolved' | 'auth' | 'own' | 'keyless' | 'unchosen' | null; route?: { profile: string; provider: string; readable: boolean; listed: boolean } | null; availability: string; pickup: 'off' | 'unobserved' | 'test_only' | 'in_use'; last: MachineWork | null; test: MachineWork | null }[];
}
export type BoardWait =
  | { kind: 'needs'; thread: string; session: string | null }
  | { kind: 'work'; thread: string | null; session: string | null; mission: string; task: string; title: string; phase: 'reported' | 'waiting'; standing: string; queued?: boolean; held?: boolean; since?: string | null; why?: string | null; pulsed?: boolean };
interface InstallSample {
  rev: string; at: number; ms: number; local_ms?: number;
  ci?: { pr: number; run: number; queue_seconds: number; run_seconds: number };
}
type BoardJournal = Omit<Journal, 'entries' | 'missions'> & {
  missions: { id: string; revisions: { title: string }[] }[];
};

export interface HomePromise { id: string; thread: string; actor: string; body: string; deadline: string; overdue: boolean }
export interface HomeResult { mission: string; task: string; title: string; thread: string | null; at: string | null; by: string | null }
export interface CheckHold { reason?: string; by?: string; question?: string; respondent?: string; answer?: string; state?: string; thread?: string }
export interface CheckMove { id: string; thread: string; by: string; at: string }
export interface CheckItem { task: string; state: string; since?: string; next?: string; hold?: CheckHold; comment?: CheckMove; changed?: boolean }
export interface GoalCheck { state: 'changed' | 'uncertain' | 'unobserved' | 'stale' | 'stalled' | 'unconfirmed' | 'watching' | 'paused' | 'waiting' | 'recovered' | 'clear'; at: string | null; age_seconds: number | null; changed_open?: number; watching: number; stalled: number; unrouted: number; paused: number; waiting: number; unconfirmed: number; recovered: number; commented: number; silent: number; oldest_since: string | null; moved: CheckMove | null; items: CheckItem[] }
export interface HomeGoal { mission: string; repository: string; title: string; closed: boolean; met: number; total: number; last: HomeResult | null; latest_known: boolean; open: number; working: number; ready: number; reported: number; waiting: number; held: number; queued: number; more: number; check?: GoalCheck }
export interface HomeBlock { mission: string; goal_title: string; task: string; title: string; thread: string | null; state: 'on_hold' | 'queued' | 'waiting' | 'verify_failed' | 'queue_blocked'; reason: string; who: string | null; main: boolean; former: boolean; since: string | null }
export interface HomeMainReceiver { session: string; receiver: string; label: string; detail: string; action: string; pending: number; observed_at: string }
export interface HomeStalled { main_missing: boolean; main_receiver?: HomeMainReceiver | null; wip_full: boolean; wip_open: number; wip_limit: number; conditions_attention: number; conditions_unknown: number; conditions_board: string | null }
export interface Home { promises: HomePromise[]; recent: HomeResult | null; goals: HomeGoal[]; blocked: HomeBlock[]; stalled: HomeStalled; installed: Installed | null }
export interface Workspace {
  amendment_cursors?: Record<string, string>;
  comment_cursors?: Record<string, string>;
  screen_pending?: boolean;
  message_state?: { thread: string; readers: { session: string; comments: string[] }[]; uncovered: string[]; recent: string[] };
  partial?: boolean;
  scope?: string;
  home?: Home;
  read_publications?: string[];
  waiting?: BoardWait[];
  push_decisions?: number | null;
  push_delivery?: import('./push').PushStatus['delivery'] | null;
  schema: 'ac.workspace.v3'; actor: string; files?: string | null; overlord?: string | null; panes?: Record<string, { host: string; pane: string }>; journal: BoardJournal; sessions: Session[]; grants: Grant[]; commissions: Commission[]; frames: Frame[]; questions: Question[]; decisions?: Decision[]; interpretations: Interpretation[];
  stats?: Stats;
  perf?: { history?: InstallSample[]; level: 'ok' | 'attention' | 'unknown'; summary: string; rev: string | null; ms: number | null; prev_ms: number | null; ratio: number | null; stale: boolean };
  installed?: Installed | null;
  schedules?: Schedule[];
  threads: Thread[]; goals: Goal[]; boards: { list: Whiteboard[]; no_area: { goals: number; threads: number } }; links: { group: string; repository: string | null; title: string; text: string; board: string | null; page: string | null; path: string | null }[]; repositories: Repository[]; comments: Comment[]; wiki: { proposals: Proposal[]; publications: Publication[]; owed: OwedWiki[]; decisions_made: DecisionMade[]; report_reviews?: ReportReview[] };
  terminal_openings?: TerminalOpening[];
  promises?: PromiseRecord[];
  owed_replies?: OwedReply[];
  message_outcomes?: MessageOutcome[];
  terminal?: TerminalSpeech;
  message_partitions?: Partition[];
  drafts?: Draft[];
  delivery: { prior_main?: Record<string, { session: string; evidence: 'acknowledged' | 'sent' | 'seen' | 'hook'; attempt: string | null }>; attempts: DeliveryAttempt[]; receivers: Receiver[]; pending: { thread: string; session: string; count: number; commander?: string[]; messages?: { id: string; actor: string; recorded_at: string; body: string; digest: string; amended_at?: string | null }[]; due_at?: string }[] };
  conditions?: Condition[];
  main_conversation?: string | null;
  wip: { max_open_goals: number; open_goals: number; full: boolean };
  retro: { time_kst: string; period_hours: number; latest: { id: string; thread: string; window_start: string; window_end: string; next_proposal: string } | null };
  seat?: { machines?: Machine[]; enabled: boolean; skip: string[]; unknown_skip?: string[]; version: number; reason: string | null };
  /** One-place briefing a returning main reads: instructions by standing, with open work, promises and waiting reports. */
  main_brief?: { possible_answers?: { thread: string; question: string; comment: string; body: string }[]; main_session: string | null; instructions: { id: string; thread: string; body: string; standing: 'valid' | 'superseded' | 'uncertain'; reason: string; digest: string; recorded_at: string }[]; superseded_texts: { id: string; thread: string; body: string; digest: string; reason: string }[]; open_work: { id: string; title: string; phase: string }[]; open_promises: { id: string; thread: string; body: string; deadline: string }[]; waiting_delivery: { thread: string; session: string; count: number; messages?: { id: string; actor: string; recorded_at: string; body: string; digest: string; amended_at?: string | null }[] }[]; main_receiver?: { session: string; receiver: string; label: string; detail: string; action: string; blocked: boolean; observed_at: string } | null; waiting_tasks: string[] };
}
/** The rows that a list of decisions and the menu of boards read. The full board carries them,
and so does the first read of a phone, which carries nothing else. */
export interface Listing {
  goal_proposals?: Pick<OwedReply, 'thread' | 'comment' | 'session' | 'goal_proposal'>[];
  owed_replies?: OwedReply[];
  actor: string; overlord?: string | null;
  home?: Home;
  sessions: Pick<Session, 'id' | 'label' | 'engine'>[];
  questions: Question[]; decisions?: Decision[]; threads: Thread[];
  /** Every goal by name; a goal still on the goal overview also carries its pulse. */
  goals: (Pick<Goal, 'mission' | 'repository' | 'title' | 'closed'> & { pulse?: Pulse })[];
  installed?: Installed | null;
  boards: Workspace['boards']; repositories: Repository[];
  frames: Pick<Frame, 'id' | 'title'>[];
  comments: Pick<Comment, 'thread' | 'body' | 'landing_review'>[];
  journal: { tasks: (Pick<Task, 'id' | 'mission'> & { revisions: Pick<TaskRevision, 'title'>[] })[]; missions: BoardJournal['missions'] };
  wiki: { publications: Pick<Publication, 'id' | 'title' | 'state'>[] };
  seat?: Workspace['seat'];
  push_decisions?: number | null; push_delivery?: Workspace['push_delivery'];
}
/** The first read of a phone: the decisions waiting for the viewer, the boards and only the rows
they name. It is never a Workspace: goals, conversations and messages beyond those rows are not
in it, so nothing may conclude from it that they are absent. `written` counts the viewer's drafts. */
export interface First extends Listing { view: 'first'; written: number }
export const isFirst = (data: First | Workspace): data is First => 'view' in data;

export const isScreen = (data: Workspace | First): data is Workspace & { screen: true } => 'screen' in data && (data as { screen?: unknown }).screen === true;
export function screenHeaders(data: Workspace, selected: string): Record<string, string> {
  const headers: Record<string, string> = { 'AC-Refresh': '1' };
  if (!selected) return headers;
  headers['AC-Thread'] = selected;
  headers['AC-After-Amendment'] = data.amendment_cursors?.[selected] ?? '0';
  const after = data.comment_cursors?.[selected];
  if (after && after !== '0') headers['AC-After'] = after;
  return headers;
}
const rowsById = <T extends Record<string, unknown>>(oldRows: T[], newRows: T[], key: string, merge?: (before: T, row: T, incoming: T) => T): T[] => {
  const merged = [...oldRows];
  const at = new Map(merged.map((row, index) => [JSON.stringify(row[key]), index]));
  for (const row of newRows) {
    const id = JSON.stringify(row[key]);
    const index = at.get(id);
    if (index === undefined) {
      at.set(id, merged.length);
      merged.push(row);
      continue;
    }
    const before = merged[index]!;
    const both = { ...before, ...row } as T;
    merged[index] = merge ? merge(before, both, row) : both;
  }
  return merged;
};
const keptSummary = (before: Record<string, unknown>, row: Record<string, unknown>) => {
  if (row.summary_preview === true && typeof before.summary === 'string' && typeof row.summary === 'string' && before.summary.startsWith(row.summary)) {
    row = { ...row, summary: before.summary };
  }
  if (row.body_preview === true && typeof before.body === 'string' && typeof row.body === 'string' && before.body.startsWith(row.body)) {
    row = { ...row, body: before.body };
  }
  delete row.summary_preview;
  delete row.body_preview;
  return row;
};
const commentDigest = (row: Record<string, unknown>) => {
  const amended = row.amended as { digest?: string } | undefined;
  const source = row.source as { snapshot?: string } | undefined;
  return amended?.digest ?? source?.snapshot ?? '';
};
const correction = (row: Record<string, unknown>) => (row.amended as { sequence?: number } | undefined)?.sequence ?? 0;
const mergeComment = (before: Record<string, unknown>, row: Record<string, unknown>, incoming: Record<string, unknown>) => {
  if (correction(incoming) < correction(before)) return before;
  const preview = incoming.preview === true, beforePreview = before.preview === true, same = commentDigest(before) === commentDigest(incoming);
  const out = { ...before, ...row };
  if (!preview) { delete out.preview; return out; }
  if (!beforePreview && same) {
    if (typeof before.body === 'string') out.body = before.body;
    if (before.amended) out.amended = before.amended;
    delete out.preview;
  } else {
    if (beforePreview && same && typeof before.body === 'string' && typeof incoming.body === 'string' && before.body.length > incoming.body.length && incoming.body.endsWith('…') && before.body.startsWith(incoming.body.slice(0, -1))) out.body = before.body;
    out.preview = true;
  }
  if (Array.isArray(before.images) && before.images.length && !(Array.isArray(incoming.images) && incoming.images.length)) out.images = before.images;
  return out;
};
const maxCursors = (before: Record<string, string> | undefined, next: Record<string, string>) => { const out = { ...before }; for (const [key, value] of Object.entries(next)) if (!out[key] || Number(value) > Number(out[key])) out[key] = value; return out; };
const mergeTask = (before: Record<string, unknown>, next: Record<string, unknown>) => {
  const out: Record<string, unknown> = { ...before, ...next };
  for (const key of ['revisions', 'reports', 'assessments', 'sorties']) {
    const oldRows = Array.isArray(before[key]) ? before[key] as Record<string, unknown>[] : [];
    const newRows = Array.isArray(next[key]) ? next[key] as Record<string, unknown>[] : [];
    if (!Array.isArray(next[key])) continue;
    const rows = rowsById(oldRows, newRows, key === 'revisions' ? 'revision' : 'id', keptSummary);
    out[key] = key === 'revisions'
      ? rows.sort((a, b) => Number(a.revision) - Number(b.revision))
      : rows.sort((a, b) => String(a.recorded_at ?? '').localeCompare(String(b.recorded_at ?? '')));
  }
  return out;
};
export function mergeScreen(current: Workspace, next: Workspace & { screen?: true }): Workspace {
  const update: Record<string, unknown> = { ...next };
  delete update.screen;
  const merged: Record<string, unknown> = { ...current, ...update };
  for (const key of ['message_outcomes', 'message_partitions', 'work_sources']) {
    if (Array.isArray(update[key]) && (update[key] as unknown[]).length === 0 && current[key as keyof Workspace] !== undefined) {
      merged[key] = current[key as keyof Workspace];
    }
  }
  if (next.amendment_cursors) merged.amendment_cursors = maxCursors(current.amendment_cursors, next.amendment_cursors);
  if (next.comment_cursors) merged.comment_cursors = maxCursors(current.comment_cursors, next.comment_cursors);
  merged.screen_pending = next.screen_pending === true;
  if (Array.isArray(update.comments)) {
    merged.comments = rowsById(current.comments as unknown as Record<string, unknown>[], update.comments as Record<string, unknown>[], 'id', mergeComment)
      .sort((a, b) => Number(a.sequence) - Number(b.sequence));
  }
  delete merged.message_state;
  if (next.message_state) {
    const { thread, readers, ...marks } = next.message_state, by = new Map<string, string[]>(), uncovered = new Set(marks.uncovered), recent = new Set(marks.recent);
    for (const { session, comments } of readers) for (const id of comments) by.set(id, [...by.get(id) ?? [], session]);
    merged.comments = (merged.comments as Workspace['comments']).map(row => row.thread === thread ? { ...row, acknowledged_by: by.get(row.id) ?? [], mark: uncovered.has(row.id) ? 'uncovered' : recent.has(row.id) ? 'recent' : 'covered' } : row);
  }
  if (Array.isArray(update.owed_replies)) {
    const oldOwed = new Map(((current.owed_replies ?? []) as unknown as Record<string, unknown>[]).map(row => [JSON.stringify(row.comment), row]));
    merged.owed_replies = (update.owed_replies as unknown as Record<string, unknown>[]).map(row => {
      const before = oldOwed.get(JSON.stringify(row.comment));
      return before ? keptSummary(before, { ...before, ...row }) : row;
    });
  }
  if (update.wiki && typeof update.wiki === 'object') {
    const before = current.wiki, after = update.wiki as Workspace['wiki'];
    merged.wiki = {
      ...before, ...after,
      proposals: rowsById(before.proposals as unknown as Record<string, unknown>[], after.proposals as unknown as Record<string, unknown>[], 'id', mergeWikiRow),
      publications: rowsById(before.publications as unknown as Record<string, unknown>[], after.publications as unknown as Record<string, unknown>[], 'id', mergeWikiRow).map(row => ({
        ...row,
        raised: Array.isArray(row.raised) ? row.raised : [],
        decisions: Array.isArray(row.decisions) ? row.decisions : [],
      })),
    };
  }
  if (Array.isArray(update.questions)) merged.questions = rowsById(current.questions as unknown as Record<string, unknown>[], update.questions as unknown as Record<string, unknown>[], 'id', mergeQuestion);
  if (update.journal && typeof update.journal === 'object') {
    const before = current.journal, after = update.journal as Workspace['journal'];
    const oldTasks = new Map(before.tasks.map(task => [task.id, task as unknown as Record<string, unknown>]));
    const tasks = after.tasks.map(task => oldTasks.has(task.id) ? mergeTask(oldTasks.get(task.id)!, task as unknown as Record<string, unknown>) : task);
    merged.journal = { ...before, ...after, tasks, missions: after.missions ?? before.missions };
  }
  if (update.main_brief && typeof update.main_brief === 'object') {
    merged.main_brief = { ...current.main_brief, ...(update.main_brief as Workspace['main_brief']) };
  }
  return merged as unknown as Workspace;
}
/** One authenticated read per id, kept until it fails so that a later call reads again. */
export function cachedRead(url: (id: string) => string, token: () => string, failure: string, read: (response: Response) => Promise<string>) {
  const cache = new Map<string, Promise<string>>();
  return (id: string): Promise<string> => {
    if (!cache.has(id)) cache.set(id, (async () => {
      const response = await fetch(url(id), { headers: { Authorization: `Bearer ${token()}` }, signal: AbortSignal.timeout(10000) });
      if (!response.ok) throw new Error(failure);
      return await read(response);
    })().catch(e => { cache.delete(id); throw e; }));
    return cache.get(id)!;
  };
}
export const narrow = () => !matchMedia('(min-width: 900px)').matches;
/** Whether a composer keeps text on this device for the identity, under the keys Composer gives it. */
export function composing(actor: string) {
  try { return Object.keys(localStorage).some(key => actor === 'commander' ? key.startsWith('ac.compose.') && !key.startsWith('ac.compose.actor.') : key.startsWith(`ac.compose.actor.${actor}.`)); }
  catch { return false; /* @recovery Without storage nothing is kept on this device. */ }
}

export interface Condition { session: string; subject: string; level: 'ok' | 'attention' | 'unknown'; reported: 'ok' | 'attention' | 'unknown'; stale: boolean; summary: string; since: string; observed_at: string; valid_seconds: number; occurrence?: { id: number; kind: 'condition' | 'outage'; cause: 'attention' | 'unknown'; began_at: string; placement: 'owner' | 'main' | 'waiting'; state: string; told: string | null } | null }
export interface Receiver { refused?: DeliveryAttempt['messages']; session: string; receiver: string; label: string; detail: string; action?: string; blocked?: boolean; observed_at: string }
export interface DeliveryAttempt { id: string; thread: string; session: string; provider_session: string; generation: number; hook?: boolean; messages: { id: string; digest: string; corrects?: number }[]; sent_at: string; seen_at: string | null; problem?: string }
export interface Submission { key: string; command: Record<string, unknown> }
/** Written text its author has not sent, kept by the workspace for that author alone; posting `command` under `id` sends it. */
export interface Draft { id: string; revision: number; command: Record<string, unknown> & { operation: 'comment' | 'discuss'; body: string; thread?: string; target?: Target; images?: string[]; report?: string }; written_at: string; revised_at: string }
/** The conversation or board a draft was written in. */
export const contextOf = (command: Draft['command']) => command.thread ? `thread.${command.thread}${command.report ? `.report.${command.report}` : ''}` : `board.${targetKey(command.target!)}`;
export interface Departing extends Submission { saving?: boolean }
export interface Outgoing { id: string; command: Draft['command']; label: string }
/** Project only outstanding conversation comments. The request key becomes the recorded comment ID. */
export function outgoingComments(data: Workspace, saved: Submission[], departing: Departing[], pending: SavedSubmission | null, activeSubmission: string): Outgoing[] {
  const rows = new Map<string, Departing>();
  for (const item of saved) rows.set(item.key, item);
  for (const item of departing) rows.set(item.key, item);
  const local = pending?.actor === data.actor ? pending : null;
  if (local) rows.set(local.input.key, local.input);
  const result: Outgoing[] = [];
  for (const { key, command, saving } of rows.values()) {
    if (command.operation !== 'comment' || command.report || typeof command.body !== 'string') continue;
    const requested = local?.input.key === key;
    const committed = saved.some(item => item.key === key) || (requested && !!local?.committed);
    const label = echo(data.comments.some(c => c.id === key), committed, requested, activeSubmission === `${data.actor}:${key}`, !!saving);
    if (label) result.push({ id: key, command: command as Draft['command'], label });
  }
  return result;
}

/** What a key press in a text input asks for. */
export const pressed = (e: KeyboardEvent) => keyAction(e.key === 'Enter', e.metaKey || e.ctrlKey, e.shiftKey, e.isComposing || e.keyCode === 229);
/** `hold` names an open edit that must be saved before anything is sent; each change answers whether the workspace kept it, and `reason` says why the last one was not. */
export interface Outbox { actor: string; connection: number; writes: Map<string, Promise<boolean>>; posted(id: string): boolean; items: Draft[]; outgoing: Outgoing[]; failures: Record<string, string>; locked: string | null; sending: boolean; online: boolean; reason: string; write(command: Draft['command'], id?: string, posting?: boolean): Promise<boolean>; revise(id: string, body: string): Promise<boolean>; remove(id: string): Promise<boolean>; hold(save: () => Promise<boolean>): () => void; sendAll(prepare?: () => Promise<boolean>): Promise<void> }
export interface SavedSubmission { input: Submission; actor: string; committed?: boolean; previousComment?: string | null }
/** Draft requests and receipt storage are scoped to the identity that started them. */
export function draftStore(endpoint: string, token: () => string, connection: () => number, changed: () => void,
  warn: (message: string) => void, fail: (message: string, reread: boolean) => void) {
  function forget(item: SavedSubmission) {
    if (loadPending(item.actor)?.input.key === item.input.key) localStorage.removeItem(`ac.pending.actor.${item.actor}`);
  }
  function loadPending(actor: string): SavedSubmission | null {
    try { return JSON.parse(localStorage.getItem(`ac.pending.actor.${actor}`) ?? 'null'); }
    catch { warn('A saved submission could not be decoded. Its original record is retained.'); return null; }
  }
  // Keeps a draft with the workspace, or removes it when no command is given; a refusal leaves its reason for the input that asked and the current drafts are read again.
  async function draft(id: string, revision: number, command?: Draft['command']): Promise<Draft | null> {
    const epoch = connection();
    try {
      const response = await fetch(`${endpoint}/drafts/${id}${command ? '' : `?revision=${revision}`}`, { method: command ? 'PUT' : 'DELETE', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token()}` }, body: command && JSON.stringify({ revision, command }), signal: AbortSignal.timeout(15000) });
      const result = await response.json();
      if (epoch !== connection()) return null;
      changed();
      if (response.ok) return result;
      fail(result.error ?? 'The workspace refused it.', true);
    } catch (cause) { if (epoch === connection()) fail(`The workspace could not be reached: ${cause instanceof Error ? cause.message : String(cause)}`, false); }
    return null;
  }
  return { loadPending, forget, draft };
}
export function basis(task: Task): Basis {
  return { mission_revision: task.revisions.at(-1)!.mission_revision, revision: task.state.revision, generation: task.state.generation };
}
export function safeLink(value: string): string | undefined {
  try { const url = new URL(value); return ['https:', 'http:'].includes(url.protocol) ? url.href : undefined; }
  catch { return undefined; }
}
export function fileLink(data: Workspace, reference: string, from: string): string | undefined {
  const [, path, line] = /^(\/.*?)(?::(\d+))?$/.exec(reference) ?? [];
  return safeLink(reference) ?? (data.files && path ? `${data.files}?file=${encodeURIComponent(path)}${line ? `&line=${line}` : ''}&from=${encodeURIComponent(from)}` : undefined);
}
export function terminalLink(data: Workspace, thread: Thread, from: string): string | undefined {
  const shown = data.panes?.[thread.id];
  return data.overlord && shown ? `${data.overlord}/t/${encodeURIComponent(shown.host)}/${encodeURIComponent(shown.pane.replace(/^%/, ''))}?from=${encodeURIComponent(from)}` : undefined;
}
/** The repository a whiteboard is drawn under; the board of everything else has none and belongs to the company. */
export const repositoryOf = (data: Listing, key: string): string => data.boards.list.find(b => b.key === key)?.repository ?? '';
const part = (value: string) => encodeURIComponent(value).replaceAll('%3A', ':');
/** The address of a repository, of a whiteboard under it, or of a conversation on the board: the company is the root. */
export const addressOf = (data: Listing, root: string, key: string, thread?: string) => root + [repositoryOf(data, key), key, thread ?? ''].filter(Boolean).map(part).join('/');
/** The address of a repository's own screen. */
export const repositoryAddress = (root: string, slug: string) => root + part(slug);
/** Where an old address's first segment leads: a registered repository, a board key, or neither. */
export const segmentOf = (data: Listing, first: string | undefined) => first === undefined ? 'missing' : segment(data.repositories.some(r => r.slug === first), first === 'other' || first.includes(':'));
export function targetKey(target: Target): string { return target.kind === 'main' ? 'main' : `${target.kind}:${target.id}`; }
export function threadTitle(data: Listing, thread: Thread): string {
  const frame = frameOf(data, thread);
  if (frame) return frame.title;
  if (thread.target.kind === 'task' && thread.target.id === thread.id) return parentTitle(data, thread.target);
  const first = data.comments.find(c => c.thread === thread.id && !isLandingRecord(c));
  if (first?.body) return first.body.trim().replace(/\s+/g, ' ').slice(0, 95);
  const target = thread.target;
  if (target.kind === 'task' || target.kind === 'mission') return parentTitle(data, target);
  if (target.kind === 'session') return data.sessions.find(s => s.id === target.id)?.label ?? target.id;
  return target.kind === 'main' ? 'Main role' : target.id;
}
export type Submit = (command: Record<string, unknown>, key?: string) => Promise<boolean>;
export interface Critique { required: number; reason: string; exception: string | null }
export interface Disposition { finding: string; decision: string; reason: string; resolution: { reference: string; observation: string }[] }
export interface DispositionRecord { id: string; actor: string; recorded_at: string; dispositions: Disposition[] }
export interface RecordedReview { id: string; proposal: string; recorder: string; provenance: string; context: string; lens: string; verdict: 'pass' | 'block' | 'defer'; complete: boolean; available: boolean; unread: string; evidence: { reference: string; observation: string }[]; findings: { id: string; description: string; evidence: { reference: string; observation: string }[] }[]; dispositions: Disposition[]; disposition_history: DispositionRecord[]; commit: string | null; receipt: string | null }
/** The review status the server computed (Board.lean reviewStatus) for one report's own commit. */
export interface ReportReview { task: string; report: string; status: 'unknown' | 'pass' | 'overruled' | 'blocked'; receipt: string | null }
export interface DecisionMade { thread: string; question: string; question_body: string; answer: string; answer_body: string }
export interface Raised { thread: string; kind: string; reference: string }
export interface OwedWiki { thread: string; task: string | null; owner: string; label: string; needs_new_proposal: boolean }
export interface Proposal { content_omitted?: boolean; html_omitted?: boolean; id: string; thread: string; basis: KnowledgeBasis | null; critique: Critique | null; author_context: string; actor: string; title: string; content: string; digest: string; recorded_at: string; progress: boolean; current: boolean; review_ready: boolean; status: string; critique_status: string; reviews: RecordedReview[]; html: string; decisions: DecisionMade[]; raised: Raised[] }
export interface Publication { id: string; thread: string; proposal: string; basis: KnowledgeBasis | null; authority: { kind: string; id?: string } | null; title: string; path: string; digest: string; publisher: string; prepared_at: string; progress: boolean; state: string; resolved_at: string | null; problem: string | null; head: boolean; current: boolean; status: string; observation: string; html: string | null; decisions: DecisionMade[]; raised: Raised[] }

/** A landing review record, marked by the workspace as one, is a record and not something said in the conversation. */
export const isLandingRecord = (comment: Pick<Comment, 'landing_review'>) => comment.landing_review != null;
/** The last thing said in a conversation: who, when and the first line, so it is known without opening it. */
export function lastWords(data: Workspace, thread: Thread): { who: string; at: string; line: string } | undefined {
  const last = data.comments.filter(c => c.thread === thread.id && !isLandingRecord(c)).at(-1);
  const closed = last && data.questions.find(q => q.id === last.id)?.withdrawal;
  if (closed) return { who: actorName(data, closed.actor), at: closed.recorded_at, line: `Withdrawn · ${closed.reason.trim().split('\n')[0]}` };
  return last && { who: actorName(data, last.actor), at: last.recorded_at, line: last.body.trim().split('\n')[0].replace(/\s+/g, ' ') };
}
export function latestReport(data: Workspace, taskId: string) {
  const task = data.journal.tasks.find(t => t.id === taskId);
  return task?.reports.find(report => report.id === task.latest_report);
}

/** A time of day, or the date once it is older; it never counts up, so what is drawn does not change as the clock moves. */
export const stamp = (at: string) => { const d = new Date(at); return d.toDateString() === new Date().toDateString() ? d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : d.toLocaleDateString([], { month: 'short', day: 'numeric' }); };
/** The one-line review status for a report's own commit, as the server computed it from the reviews
recorded with that commit (Board.lean reviewStatus); the client draws it and decides nothing. */
export function reviewLine(data: Workspace, report: { id: string; commit: string | null }): string {
  if (!report.commit) return 'Review: unknown · no commit';
  const short = report.commit.slice(0, 7);
  const found = data.wiki.report_reviews?.find(r => r.report === report.id);
  if (!found || found.status === 'unknown') return `Review: unknown · no credited review for ${short}`;
  if (found.status === 'blocked') return `Review: blocked · ${short}`;
  if (found.status === 'overruled') return `Review: block overruled · ${found.receipt}`;
  return `Review: pass · ${found.receipt}`;
}
export function frameOf<D extends Listing>(data: D, thread: Thread): D['frames'][number] | undefined { return data.frames.find(f => f.id === thread.interpretation?.frame); }
export function actorName(data: Listing, actor: string | null): string { return actor === 'commander' ? 'You' : data.sessions.find(s => s.id === actor)?.label ?? actor ?? 'No owner'; }
export function parentTitle(data: Listing, target: Target): string {
  if (target.kind === 'main') return 'Main';
  if (target.kind === 'mission') return data.goals.find(g => g.mission === target.id)?.title ?? target.id;
  if (target.kind === 'task') return data.journal.tasks.find(t => t.id === target.id)?.revisions.at(-1)?.title ?? target.id;
  if (target.kind === 'session') return actorName(data, target.id);
  return target.id;
}
/** The key of the whiteboard a conversation is on. */
export const placeOf = (data: Listing, thread: Thread) => data.boards.list.find(b => b.threads.includes(thread.id))?.key ?? 'other';
/** The key of the whiteboard that draws a target: a goal's, or the one for everything else. */
export function keyOfTarget(data: Listing, target: Target): string {
  const mission = target.kind === 'mission' ? target.id : target.kind === 'task' ? data.journal.tasks.find(t => t.id === target.id)?.mission : undefined;
  return mission && data.boards.list.some(b => b.key === `mission:${mission}`) ? `mission:${mission}` : 'other';
}
/** Whether a goal has left the goal overview: closed with none of its work undecided (Lean `settled`). */
export const isSettled = (goal: Goal) => settled(goal.closed, goal.work.some(w => w.undecided));
export function areaGoals(data: Workspace, board: Whiteboard) {
  const members = data.goals.filter(goal => board.goals.includes(goal.mission));
  return { open: members.filter(goal => !goal.closed), closed: members.filter(goal => goal.closed) };
}
/** What a post-it written on a whiteboard is about: its goal, or main; an area has no target. */
export const targetOf = (board: Whiteboard): Target | null => board.kind === 'goal' ? { kind: 'mission', id: board.key.slice('mission:'.length) } : board.kind === 'other' ? { kind: 'main' } : null;
export function boardOf(data: Workspace, key: string): Board | undefined {
  const found = data.boards.list.find(b => b.key === key); const target = found && targetOf(found);
  return found && target ? { key, target, title: found.title, threads: found.threads.flatMap(id => data.threads.filter(t => t.id === id)) } : undefined;
}
/** How long ago a recorded time was, in whole minutes, hours and days, never negative. */
export function elapsed(since: string, now: number): string {
  const minutes = Math.max(0, Math.floor((now - Date.parse(since)) / 60000));
  const [days, hours] = [Math.floor(minutes / 1440), Math.floor(minutes / 60) % 24];
  return days ? `${days}d ${hours}h` : hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
}
