import { hookRecorded, inputLabels, inputState } from './input-status.generated.ts';
import { actorName, digestOf, type Comment, type Thread, type ThreadsState } from '../threads/threads.ts';

export interface Receiver { refused?: DeliveryAttempt['messages']; session: string; receiver: string; label: string; detail: string; action?: string; blocked?: boolean; observed_at: string }
export interface DeliveryAttempt { id: string; thread: string; session: string; provider_session: string; generation: number; hook?: boolean; messages: { id: string; digest: string; corrects?: number }[]; sent_at: string; seen_at: string | null; problem?: string }
export interface DeliveryState extends ThreadsState {
  delivery: { prior_main?: Record<string, { thread: string; digest: string; session: string; evidence: 'acknowledged' | 'sent' | 'seen' | 'hook'; attempt: string | null }>; attempts: DeliveryAttempt[]; receivers: Receiver[]; pending: { thread: string; session: string; count: number; commander?: string[]; messages?: { id: string; actor: string; recorded_at: string; body: string; digest: string; amended_at?: string | null }[]; due_at?: string }[] };
  /** One-place briefing a returning main reads: instructions by standing, with open work, promises and waiting reports. */
  main_brief?: { possible_answers?: { thread: string; question: string; comment: string; body: string }[]; main_session: string | null; instructions: { id: string; thread: string; body: string; standing: 'valid' | 'superseded' | 'uncertain'; reason: string; digest: string; recorded_at: string }[]; superseded_texts: { id: string; thread: string; body: string; digest: string; reason: string }[]; open_work: { id: string; title: string; phase: string }[]; open_promises: { id: string; thread: string; body: string; deadline: string }[]; waiting_delivery: { thread: string; session: string; count: number; messages?: { id: string; actor: string; recorded_at: string; body: string; digest: string; amended_at?: string | null }[] }[]; main_receiver?: { session: string; receiver: string; label: string; detail: string; action: string; blocked: boolean; observed_at: string } | null; waiting_tasks: string[] };
}

export function inputStatus(data: DeliveryState, thread: Thread, messageId?: string | null) {
  const messages = data.comments.filter(c => c.thread === thread.id && c.actor === 'commander');
  const message = messageId === undefined ? messages.at(-1) : messages.find(c => c.id === messageId);
  if (!message) return null;
  return { message, label: messageDelivery(data, thread, message) };
}

export function messageDelivery(data: DeliveryState, thread: Thread, message: Comment, source = false) {
  const digest = digestOf(message);
  const matches = (m: { id: string; digest: string }) => m.id === message.id && m.digest === digest;
  const attempts = data.delivery.attempts.filter(a => a.thread === thread.id && a.messages.some(matches));
  const receiverFor = (session: string | null) => data.delivery.receivers.find(r => r.session === session && (!r.refused?.length || r.refused.some(matches)));
  function status(session: string | null, identify = false) {
    const attempt = attempts.findLast(a => a.session === session);
    const state = inputState(true, !!session, !!session && message.acknowledged_by.includes(session), !!attempt, !!attempt?.seen_at);
    const receiver = receiverFor(session);
    if (state === 'observed' || state === 'held') return `${inputLabels[state]} ${actorName(data, session)}`;
    const label = state === 'attempted' ? attemptLabel(attempt) : state === 'waiting' && receiver ? waiting(receiver) : inputLabels[state];
    return identify ? `${actorName(data, session)} · ${label}` : label;
  }
  const main = data.main_brief?.main_session;
  const pendingMain = data.delivery.pending.some(p => p.thread === thread.id && p.session === main && p.commander?.includes(message.id));
  const previous = data.delivery.prior_main?.[message.id];
  const prior = previous?.thread === thread.id && previous.digest === digest && message.acknowledged_by.includes(previous.session) ? previous : undefined;
  if (source) {
    const sessions = new Set(message.acknowledged_by);
    for (const a of attempts) sessions.add(a.session);
    for (const p of data.delivery.pending) {
      if (p.thread !== thread.id) continue;
      const selected = p.messages?.length ? p.messages.some(matches)
        : p.commander?.includes(message.id) || receiverFor(p.session)?.refused?.length;
      if (selected) sessions.add(p.session);
    }
    return [...sessions].map(s => prior?.session === s && prior.evidence === 'acknowledged'
      ? `Acknowledged by ${actorName(data, s)}` : status(s, true)).join(' / ') || 'No receipt confirmed';
  }
  if (prior && main && main === thread.session && thread.route_role === 'main' && !pendingMain
    && !message.acknowledged_by.includes(main)) {
    const owed = data.owed_replies?.some(reply => reply.session === main && reply.comment === message.id);
    const attempt = attempts.find(a => a.id === prior.attempt && a.session === prior.session);
    const label = prior.evidence === 'acknowledged' ? 'Previous main receipt'
      : prior.evidence === 'seen' && attempt?.seen_at ? `Previous main · ${inputLabels.observed} ${actorName(data, prior.session)}`
      : prior.evidence === 'hook' && !attempt ? 'Previous main · Hook request recorded'
      : `Previous main · ${attemptLabel(attempt)}`;
    return owed ? `${label} · reply due` : label;
  }
  if (!main || main === thread.session) return status(thread.session);
  const alsoMain = pendingMain
    || attempts.some(a => a.session === main) || message.acknowledged_by.includes(main);
  return alsoMain ? `Main · ${status(main)}${thread.session ? ' / ' + status(thread.session, true) : ''}` : status(thread.session);
}

export const attemptLabel = (attempt: DeliveryAttempt | undefined) => attempt?.hook ? `${hookRecorded} ${new Date(attempt.sent_at).toLocaleString()}` : attempt?.problem?.startsWith('Not delivered: ') ? attempt.problem : waiting({ label: inputLabels.attempted, detail: attempt?.problem ?? '' });
export const waiting = (receiver: { label: string; detail: string }) => receiver.detail ? `${receiver.label} · ${receiver.detail}` : receiver.label;
export const written = inputLabels[inputState(false, false, false, false, false)];
