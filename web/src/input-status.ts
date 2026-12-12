import { handed, inputLabels, inputState } from './input-status.generated.ts';
import { actorName, type Comment, type DeliveryAttempt, type Thread, type Workspace } from './workspace.ts';

export function inputStatus(data: Workspace, thread: Thread, messageId?: string | null) {
  const messages = data.comments.filter(c => c.thread === thread.id && c.actor === 'commander');
  const message = messageId === undefined ? messages.at(-1) : messages.find(c => c.id === messageId);
  if (!message) return null;
  return { message, label: messageDelivery(data, thread, message) };
}

export function messageDelivery(data: Workspace, thread: Thread, message: Comment) {
  const matches = (m: { id: string; digest: string }) => m.id === message.id && m.digest === (message.amended?.digest ?? message.source.snapshot);
  const attempts = data.delivery.attempts.filter(a => a.thread === thread.id && a.messages.some(matches));
  function status(session: string | null, identify = false) {
    const attempt = attempts.findLast(a => a.session === session);
    const state = inputState(true, !!session, !!session && message.acknowledged_by.includes(session), !!attempt, !!attempt?.seen_at);
    const receiver = data.delivery.receivers.find(r => r.session === session && (!r.refused?.length || r.refused.some(matches)));
    if (state === 'seen') return `${inputLabels.seen} ${actorName(data, session)}`;
    const label = state === 'sent' ? sent(attempt, inputLabels.sent) : state === 'waiting' && receiver ? waiting(receiver) : inputLabels[state];
    return identify ? `${actorName(data, session)} · ${label}` : label;
  }
  const main = data.main_brief?.main_session;
  if (!main || main === thread.session) return status(thread.session);
  const alsoMain = data.delivery.pending.some(p => p.session === main && p.commander?.includes(message.id))
    || attempts.some(a => a.session === main) || message.acknowledged_by.includes(main);
  return alsoMain ? `Main · ${status(main)}${thread.session ? ' / ' + status(thread.session, true) : ''}` : status(thread.session);
}

export const sent = (attempt: DeliveryAttempt | undefined, label: string) => attempt?.hook ? `${handed} ${new Date(attempt.sent_at).toLocaleString()}` : attempt?.problem?.startsWith('Not delivered: ') ? attempt.problem : waiting({ label, detail: attempt?.problem ?? '' });
export const waiting = (receiver: { label: string; detail: string }) => receiver.detail ? `${receiver.label} · ${receiver.detail}` : receiver.label;
export const written = inputLabels[inputState(false, false, false, false, false)];
