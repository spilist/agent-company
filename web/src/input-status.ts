import { inputLabels, inputState } from './input-status.generated.ts';
import { actorName, type Thread, type Workspace } from './workspace.ts';

export function inputStatus(data: Workspace, thread: Thread, messageId?: string | null) {
  const messages = data.comments.filter(c => c.thread === thread.id && c.actor === 'commander');
  const message = messageId === undefined ? messages.at(-1) : messages.find(c => c.id === messageId);
  if (!message) return null;
  const attempts = data.delivery.attempts.filter(a => a.thread === thread.id && a.session === thread.session && a.generation === thread.generation && a.current);
  const attempt = attempts.filter(a => a.messages.some(m => m.id === message.id && m.digest === message.source.snapshot)).at(-1);
  const state = inputState(!!thread.session, !!thread.session && message.acknowledged_by.includes(thread.session), attempt?.phase === 'uncertain', attempt?.phase === 'retryable', attempt?.phase === 'submitted');
  const pending = data.delivery.pending.find(p => p.thread === thread.id && p.session === thread.session);
  const blocker = attempts.find(a => a.id === pending?.blocked_by);
  const conflict = attempts.findLast(a => a.phase === 'retryable' && !!a.native_id);
  const connector = data.delivery.connectors.find(c => c.session === thread.session);
  return { message, label: state === 'read' ? `${inputLabels.read} ${actorName(data, thread.session)}` : state === 'retryable' && attempt?.native_id ? 'Delivery recovery conflict; inspect evidence' : inputLabels[state], blocker: state === 'waiting' && blocker && blocker.id !== attempt?.id ? blocker : undefined, conflict, noConnector: state === 'waiting' && (!connector || connector.availability === 'unavailable') };
}
