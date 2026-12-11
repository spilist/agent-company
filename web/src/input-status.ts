import { handed, inputLabels, inputState } from './input-status.generated.ts';
import { actorName, type DeliveryAttempt, type Thread, type Workspace } from './workspace.ts';

export function inputStatus(data: Workspace, thread: Thread, messageId?: string | null) {
  const messages = data.comments.filter(c => c.thread === thread.id && c.actor === 'commander');
  const message = messageId === undefined ? messages.at(-1) : messages.find(c => c.id === messageId);
  if (!message) return null;
  const attempt = data.delivery.attempts.filter(a => a.thread === thread.id && a.session === thread.session && a.messages.some(m => m.id === message.id && m.digest === (message.amended?.digest ?? message.source.snapshot))).at(-1);
  const state = inputState(true, !!thread.session, !!thread.session && message.acknowledged_by.includes(thread.session), !!attempt, !!attempt?.seen_at);
  const receiver = data.delivery.receivers.find(r => r.session === thread.session);
  return { message, label: state === 'seen' ? `${inputLabels.seen} ${actorName(data, thread.session)}` : state === 'waiting' && receiver ? waiting(receiver) : state === 'sent' ? sent(attempt, inputLabels.sent) : inputLabels[state] };
}

export const sent = (attempt: DeliveryAttempt | undefined, label: string) => attempt?.hook ? `${handed} ${new Date(attempt.sent_at).toLocaleString()}` : attempt?.problem?.startsWith('Not delivered: ') ? attempt.problem : waiting({ label, detail: attempt?.problem ?? '' });
export const waiting = (receiver: { label: string; detail: string }) => receiver.detail ? `${receiver.label} · ${receiver.detail}` : receiver.label;
export const written = inputLabels[inputState(false, false, false, false, false)];
