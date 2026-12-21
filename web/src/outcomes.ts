import { outcomeHandled } from './compose.generated.ts';
import { phaseFinished, phaseLabel } from './board.generated.ts';
import { actorName, messageOutcomes, outcomeLabel, type Comment, type MessageOutcome, type Question, type Workspace } from './workspace.ts';

export type HandlingTone = 'answered' | 'declined' | 'resolved' | 'work' | 'work-done' | 'open' | 'earlier' | 'decision';
export type HandlingKind = MessageOutcome['kind'] | 'decision' | 'none' | 'question';

export interface HandlingView {
  key: string;
  kind: HandlingKind;
  label: string;
  detail: string;
  actor: string | null;
  applies: boolean;
  handled: boolean;
  outstanding: boolean;
  tone: HandlingTone;
  question?: Question;
}

export const firstLine = (body: string, limit = 120) => body.trim().replace(/\s+/g, ' ').slice(0, limit) || 'Attached image';

export function decisionOf(data: Pick<Workspace, 'questions'>, comment: Comment): Question | undefined {
  return data.questions.find(q => q.answer === comment.id);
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
  const promise = data.promises?.find(p => p.id === outcome.reference && p.source === comment.id);
  const present = outcome.kind === 'work' ? !!task
    : outcome.kind === 'resolved' ? !!outcome.reference.trim()
    : !!reply;
  const taskFinished = !!task && phaseFinished(task.state.phase);
  const outstanding = promise?.status === 'open' || (outcome.kind === 'work' && !taskFinished);
  const reasoned = !!(outcome.reason ?? '').trim();
  const handled = outcomeHandled(outcome.kind, applies, present && !outstanding, taskFinished, reasoned);
  const status = promise ? `Promise · ${promise.status}`
    : outcome.kind === 'work' ? `Work · ${task ? phaseLabel(task.state.phase) : 'Unknown'}`
    : outcomeLabel(outcome.kind);
  const label = applies ? status : `Earlier text · ${status}`;
  const detail = outcome.kind === 'work' ? task?.revisions.at(-1)?.title ?? outcome.reference
    : outcome.kind === 'resolved' ? (outcome.reason ?? '').trim()
    : outcome.kind === 'declined' ? (outcome.reason?.trim() || reply?.body || '')
    : reply?.body ?? outcome.reason ?? '';
  const actor = reply?.actor ?? (outcome.kind === 'resolved' ? outcome.reference : null);
  const tone: HandlingTone = outstanding ? (outcome.kind === 'work' ? 'work' : 'open')
    : !applies ? 'earlier'
    : outcome.kind === 'declined' ? 'declined'
    : outcome.kind === 'work' ? (taskFinished ? 'work-done' : 'work')
    : outcome.kind === 'answered' ? 'answered'
    : outcome.kind === 'resolved' ? 'resolved'
    : 'open';
  return { key: `outcome:${outcome.kind}:${outcome.reference}`, kind: outcome.kind, label, detail: firstLine(detail, 180), actor, applies, handled, outstanding, tone };
}

function questionView(data: Workspace, comment: Comment, question: Question): HandlingView {
  if (question.answer) {
    const answer = data.comments.find(c => c.id === question.answer);
    return { key: `question:${question.id}`, kind: 'question', label: 'Answered', detail: firstLine(answer?.body ?? '', 180), actor: answer?.actor ?? null, applies: true, handled: true, outstanding: false, tone: 'answered', question };
  }
  if (question.state === 'withdrawn' || question.state === 'superseded') {
    return { key: `question:${question.id}`, kind: 'question', label: question.state === 'withdrawn' ? 'Withdrawn' : 'Superseded', detail: question.withdrawal?.reason ? firstLine(question.withdrawal.reason, 180) : '', actor: question.withdrawal?.actor ?? null, applies: true, handled: true, outstanding: false, tone: 'resolved', question };
  }
  return { key: `question:${question.id}`, kind: 'question', label: outcomeLabel('none'), detail: firstLine(question.body, 140), actor: null, applies: true, handled: false, outstanding: false, tone: 'open', question };
}

export function messageHandling(data: Workspace, comment: Comment): { decision?: Question; current: HandlingView[]; earlier: HandlingView[]; handled: boolean } {
  const decision = decisionOf(data, comment);
  const question = questionOf(data, comment);
  const task = comment.opens_task ? data.journal.tasks.find(t => t.id === comment.opens_task) : undefined;
  const views = messageOutcomes(data, comment.id).map((outcome, index) => ({ ...outcomeView(data, comment, outcome), key: String(index) }));
  const current = views.filter(view => view.applies || view.outstanding);
  const earlier = views.filter(view => !view.applies && !view.outstanding);
  if (question && comment.actor === 'commander') {
    const view = questionView(data, comment, question);
    const pending = current.filter(row => row.outstanding);
    return { current: [view, ...pending], earlier, handled: view.handled && !pending.length };
  }
  if (decision) {
    current.unshift({ key: `decision:${comment.id}`, kind: 'decision', label: 'Decision', detail: firstLine(decision.body, 140), actor: null, applies: true, handled: true, outstanding: false, tone: 'decision', question: decision });
  }
  if (task && (!comment.amended || !phaseFinished(task.state.phase))) {
    const finished = phaseFinished(task.state.phase);
    current.unshift({ key: `task:${task.id}`, kind: 'work', label: `${comment.amended ? 'Earlier text · ' : ''}Work · ${phaseLabel(task.state.phase)}`, detail: firstLine(task.revisions.at(-1)?.title ?? task.id, 180), actor: null, applies: !comment.amended, handled: finished, outstanding: !finished, tone: finished ? 'work-done' : 'work' });
  }
  return { decision, current, earlier, handled: current.length > 0 && current.every(view => view.handled) };
}

export function messageOutcomeSummary(data: Workspace, comment: Comment): string {
  const handling = messageHandling(data, comment);
  if (!handling.current.length) {
    const owed = data.owed_replies?.find(r => r.comment === comment.id);
    return owed ? `No outcome yet · Reply owed by ${actorName(data, owed.session)}` : outcomeLabel('none');
  }
  return [...new Set(handling.current.map(view => view.label))].join(' · ');
}
