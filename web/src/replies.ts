import { actorName, isLandingRecord, type Comment, type MessageOutcome, type Workspace } from './workspace.ts';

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
