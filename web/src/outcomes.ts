import { outcomeHandled } from './compose.generated.ts';
import { phaseFinished, phaseLabel } from './board.generated.ts';
import { isLandingRecord, messageOutcomes, outcomeLabel, type Comment, type MessageOutcome, type Question, type TerminalTreatment, type Thread, type Workspace } from './workspace.ts';

export type HandlingTone = 'answered' | 'declined' | 'resolved' | 'work' | 'work-done' | 'reply' | 'open' | 'earlier' | 'decision';
export type HandlingKind = MessageOutcome['kind'] | 'decision' | 'reply' | 'none' | 'question';

export interface HandlingView {
  key: string;
  kind: HandlingKind;
  label: string;
  detail: string;
  actor: string | null;
  applies: boolean;
  handled: boolean;
  tone: HandlingTone;
  question?: Question;
}

export const firstLine = (body: string, limit = 120) => body.trim().replace(/\s+/g, ' ').slice(0, limit) || 'Attached image';

export function decisionOf(data: Pick<Workspace, 'questions'>, comment: Comment): Question | undefined {
  return data.questions.find(q => q.answer === comment.id || q.recognition?.reviewed?.includes(comment.id) || (q.id === comment.id && q.recognition));
}

const questionOf = (data: Pick<Workspace, 'questions'>, comment: Comment) => data.questions.find(q => q.id === comment.id);

export function outcomeApplies(comment: Comment, outcome: MessageOutcome): boolean {
  return !comment.amended || (!!outcome.digest && outcome.digest === comment.amended.digest);
}

export function outcomeView(data: Workspace, comment: Comment, outcome: MessageOutcome): HandlingView {
  const applies = outcomeApplies(comment, outcome);
  const task = outcome.kind === 'work' ? data.journal.tasks.find(t => t.id === outcome.reference) : undefined;
  const reply = (outcome.kind === 'answered' || outcome.kind === 'declined')
    ? data.comments.find(c => c.id === outcome.reference && c.thread === comment.thread && c.actor !== 'commander')
    : undefined;
  const present = outcome.kind === 'work' ? !!task
    : outcome.kind === 'resolved' ? !!outcome.reference.trim()
    : !!reply;
  const taskFinished = !!task && phaseFinished(task.state.phase);
  const reasoned = !!(outcome.reason ?? '').trim();
  const handled = outcomeHandled(outcome.kind, applies, present, taskFinished, reasoned);
  const unreadable = !present && (outcome.kind === 'answered' || outcome.kind === 'declined');
  const label = !applies ? `Earlier text · ${outcomeLabel(outcome.kind)}`
    : unreadable ? `${outcomeLabel(outcome.kind)} · source unreadable`
    : outcome.kind === 'work' ? `Work · ${task ? phaseLabel(task.state.phase) : 'Unknown'}`
    : outcomeLabel(outcome.kind);
  const detail = outcome.kind === 'work' ? task?.revisions.at(-1)?.title ?? outcome.reference
    : outcome.kind === 'resolved' ? (outcome.reason ?? '').trim()
    : outcome.kind === 'declined' ? (outcome.reason?.trim() || reply?.body || '')
    : reply?.body ?? outcome.reason ?? '';
  const actor = reply?.actor ?? (outcome.kind === 'resolved' ? outcome.reference : null);
  const tone: HandlingTone = !applies ? 'earlier'
    : outcome.kind === 'declined' ? 'declined'
    : outcome.kind === 'work' ? (taskFinished ? 'work-done' : 'work')
    : outcome.kind === 'answered' ? 'answered'
    : outcome.kind === 'resolved' ? 'resolved'
    : 'open';
  return { key: `outcome:${outcome.kind}:${outcome.reference}`, kind: outcome.kind, label, detail: firstLine(detail, 180), actor, applies, handled, tone };
}

function questionView(data: Workspace, comment: Comment, question: Question): HandlingView {
  if (question.answer) {
    const answer = data.comments.find(c => c.id === question.answer);
    return { key: `question:${question.id}`, kind: 'question', label: 'Answered', detail: firstLine(answer?.body ?? '', 180), actor: answer?.actor ?? null, applies: true, handled: true, tone: 'answered', question };
  }
  if (question.state === 'withdrawn' || question.state === 'superseded') {
    return { key: `question:${question.id}`, kind: 'question', label: question.state === 'withdrawn' ? 'Withdrawn' : 'Superseded', detail: question.withdrawal?.reason ? firstLine(question.withdrawal.reason, 180) : '', actor: question.withdrawal?.actor ?? null, applies: true, handled: true, tone: 'resolved', question };
  }
  return { key: `question:${question.id}`, kind: 'question', label: outcomeLabel('none'), detail: firstLine(question.body, 140), actor: null, applies: true, handled: false, tone: 'open', question };
}

export function messageHandling(data: Workspace, comment: Comment): { decision?: Question; current: HandlingView[]; earlier: HandlingView[]; handled: boolean } {
  const decision = decisionOf(data, comment);
  if (decision) {
    return {
      decision,
      current: [{ key: `decision:${comment.id}`, kind: 'decision', label: 'Decision', detail: firstLine(decision.body, 140), actor: null, applies: true, handled: true, tone: 'decision', question: decision }],
      earlier: [],
      handled: true,
    };
  }
  const question = questionOf(data, comment);
  if (question && comment.actor === 'commander') {
    const view = questionView(data, comment, question);
    return { current: [view], earlier: [], handled: view.handled };
  }
  const parent = data.threads?.find(t => t.id === comment.thread);
  const taskId = parent?.target.kind === 'task' ? parent.target.id : undefined;
  const task = taskId ? data.journal.tasks.find(t => t.id === taskId) : undefined;
  const firstOrdinary = data.comments.find(c => c.thread === comment.thread && c.actor !== 'controller' && !isLandingRecord(c));
  if (comment.actor === 'commander' && task && task.reference == null && !comment.amended && firstOrdinary?.id === comment.id) {
    const finished = phaseFinished(task.state.phase);
    return {
      current: [{ key: `task:${task.id}`, kind: 'work', label: `Work · ${phaseLabel(task.state.phase)}`, detail: firstLine(task.revisions.at(-1)?.title ?? task.id, 180), actor: null, applies: true, handled: finished, tone: finished ? 'work-done' : 'work' }],
      earlier: [],
      handled: finished,
    };
  }
  const views = messageOutcomes(data, comment.id).map(outcome => outcomeView(data, comment, outcome));
  const current = views.filter(view => view.applies);
  const earlier = views.filter(view => !view.applies);
  if (!comment.amended) {
    for (const reply of data.comments.filter(c => c.reply_to === comment.id).toSorted((a, b) => a.sequence - b.sequence)) {
      current.push({ key: `reply:${reply.id}`, kind: 'reply', label: 'Reply', detail: firstLine(reply.body, 180), actor: reply.actor, applies: true, handled: true, tone: 'reply' });
    }
  }
  return { current, earlier, handled: current.length > 0 && current.every(view => view.handled) };
}

export function messageOutcomeSummary(data: Workspace, comment: Comment): string {
  const handling = messageHandling(data, comment);
  if (handling.decision) return 'Decision';
  if (!handling.current.length) return outcomeLabel('none');
  return [...new Set(handling.current.map(view => view.label))].join(' · ');
}

export function handlingForTreatment(data: Workspace, treatment: TerminalTreatment | null): HandlingView {
  if (!treatment) {
    return { key: 'treatment:none', kind: 'none', label: outcomeLabel('none'), detail: '', actor: null, applies: true, handled: false, tone: 'open' };
  }
  if (treatment.kind === 'work') {
    const goal = data.goals.find(g => g.mission === treatment.reference);
    const finished = !!goal?.closed;
    const handled = outcomeHandled('work', true, !!goal, finished, false);
    return {
      key: `treatment:work:${treatment.reference}`,
      kind: 'work',
      label: `Work · ${finished ? phaseLabel('accepted') : goal ? phaseLabel('running') : 'Unknown'}`,
      detail: firstLine(treatment.title ?? treatment.reference, 180),
      actor: null,
      applies: true,
      handled,
      tone: finished ? 'work-done' : 'work',
    };
  }
  return { key: `treatment:commissioned:${treatment.reference}`, kind: 'resolved', label: 'Commissioned', detail: 'Main commissioned', actor: null, applies: true, handled: true, tone: 'resolved' };
}

/** A session name without its long identifier: the part before the first hexadecimal run. */
export const shortActor = (name: string) => name.replace(/-[0-9a-f]{8,}.*$/i, '') || name;

export type Standing = 'decision' | 'waiting' | 'work' | 'unreadable' | 'done';
export const standingRank: Record<Standing, number> = { decision: 0, waiting: 1, unreadable: 2, work: 3, done: 4 };

/**
 * The one standing a Recent row shows for a conversation, read from each statement's own handling.
 * It judges nothing itself: a statement is open when `messageHandling` says it is not handled.
 * `said` is newest first.
 */
export function standingOf(data: Workspace, thread: Thread, said: Comment[]) {
  const views = said.map(message => ({ message, handling: messageHandling(data, message) }));
  const unreadable = views.filter(v => v.handling.current.some(c => !c.handled && c.label.endsWith('source unreadable')));
  const running = views.filter(v => !v.handling.handled && v.handling.current.some(c => c.kind === 'work' && c.label !== 'Work · Unknown'));
  const open = views.filter(v => !v.handling.handled && !unreadable.includes(v) && !running.includes(v));
  const asked = data.questions.find(q => q.thread === thread.id && q.respondent === 'commander' && q.current && !q.answer && q.state === 'yours');
  const standing: Standing = thread.status.needs_me ? 'decision' : open.length ? 'waiting' : unreadable.length ? 'unreadable' : running.length ? 'work' : 'done';
  const latest = views[0]?.handling.current.at(-1);
  const label = standing === 'decision' ? 'Needs your decision'
    : standing === 'waiting' ? (open.length > 1 ? `Awaiting reply · ${open.length}` : 'Awaiting reply')
    : standing === 'unreadable' ? 'Source unreadable'
    : standing === 'work' ? 'Work in progress'
    : latest?.label ?? 'Handled';
  // What is still open: the pending question, else the oldest statement still waiting.
  const lead = standing === 'decision' && asked ? asked.body : (open.at(-1) ?? unreadable.at(-1) ?? running.at(-1))?.message.body ?? '';
  return { standing, label, lead, latest, count: said.length, asked };
}
