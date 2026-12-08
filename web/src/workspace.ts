import type { Basis, Journal, Task } from './journal.ts';

export interface Session { id: string; engine: string; provider_session: string; label: string; registered_at: string }
export interface ImageRef { id: string; mime: string; size: number }
export interface Source { session: string; event: string; snapshot: string }
export interface Comment { sequence: number; id: string; thread: string; actor: string; body: string; recorded_at: string; source: Source; acknowledged_by: string[]; images: ImageRef[] }
export type Target = { kind: 'task' | 'mission' | 'session'; id: string } | { kind: 'main' } | { kind: 'document'; id: string; reference: string; version: string; anchor: string | null };
export interface Coverage { last_message: string | null; count: number; digest: string }
export interface KnowledgeBasis { context_revision: number; coverage: Coverage; previous: string | null; task: { expected: Basis; report: string | null } | null; mission_revision: number | null }
export interface Thread { id: string; target: Target; revision: number; generation: number; session: string | null; route_role: string | null; coverage: Coverage; basis: KnowledgeBasis }
export type Capability = 'create' | 'work' | 'manage' | 'assess' | 'publish';
export interface Grant { id: string; issuer: string; session: string; scope: { kind: 'company' } | { kind: 'target'; key: string }; capabilities: Capability[]; source: Source; reason: string; recorded_at: string; revoked_at: string | null; revocation_reason: string | null }
export interface Commission { id: string; role: 'main'; sessions: string[]; scope: Grant['scope']; capabilities: Capability[]; source: Source; reason: string; generation: number; session: string | null; revoked_at: string | null; revocation_reason: string | null }
export interface Frame { id: string; thread: string; actor: string; basis: KnowledgeBasis; title: string; summary: string; next: string; attention: 'owner' | 'main' | 'commander' | 'none'; links: Target[]; evidence: { reference: string; observation: string }[]; recorded_at: string }
export interface Question { id: string; thread: string; actor: string; basis: KnowledgeBasis; response_basis: KnowledgeBasis; body: string; options: string[]; respondent: string; affects: Target[]; supersedes: string | null; recorded_at: string; answer: string | null; superseded_by: string | null; current: boolean }
export interface Interpretation { id: string; kind: 'mission' | 'work'; thread: string; basis: KnowledgeBasis; object: string; actor: string; recorded_at: string; revision?: number; mission?: string; source?: Source; reason?: string }
export type Depth = 'overview' | 'working' | 'evidence';
export interface Board { key: string; target: Target; title: string; threads: Thread[] }
export interface Workspace {
  schema: 'ac.workspace.v3'; actor: string; journal: Journal; sessions: Session[]; grants: Grant[]; commissions: Commission[]; frames: Frame[]; questions: Question[]; interpretations: Interpretation[];
  threads: Thread[]; comments: Comment[]; wiki: { proposals: Proposal[]; publications: Publication[] };
  delivery: { attempts: DeliveryAttempt[]; connectors: Connector[]; pending: { thread: string; session: string; count: number; blocked_by: string | null; due_at?: string }[] };
  conditions?: Condition[];
  main_conversation?: string | null;
}
export interface Condition { session: string; subject: string; level: 'ok' | 'attention' | 'unknown'; reported: 'ok' | 'attention' | 'unknown'; stale: boolean; summary: string; since: string; observed_at: string; valid_seconds: number; occurrence?: { id: number; kind: 'condition' | 'outage'; cause: 'attention' | 'unknown'; began_at: string; placement: 'owner' | 'main' | 'waiting'; state: string; told: string | null } | null }
export interface Connector { session: string; provider_session: string; availability: 'idle' | 'busy' | 'question' | 'unavailable'; detail: string; observed_at: string }
export interface DeliveryAttempt { id: string; thread: string; session: string; provider_session: string; generation: number; messages: { id: string; digest: string }[]; digest: string; created_at: string; phase: 'uncertain' | 'submitted' | 'received' | 'stale' | 'retryable'; current: boolean; messages_received: boolean; native_id: string | null; submitted_at: string | null; received_at: string | null; problem: string | null; recovery: { actor: string; recorded_at: string; non_submission: { reference: string; observation: string }; quiescence: { reference: string; observation: string } } | null }
export interface Submission { key: string; command: Record<string, unknown> }
export interface SavedSubmission { input: Submission; actor: string; draft: string | null; committed?: boolean; previousComment?: string | null }
export function basis(task: Task): Basis {
  return { mission_revision: task.revisions.at(-1)!.mission_revision, revision: task.state.revision, generation: task.state.generation };
}
export const phaseName = { ready: 'Ready for pickup', running: 'In progress', waiting: 'Waiting on a condition', reported: 'Needs consumer assessment', accepted: 'Complete', cancelled: 'Cancelled' };
export function safeLink(value: string): string | undefined {
  try { const url = new URL(value); return ['https:', 'http:'].includes(url.protocol) ? url.href : undefined; }
  catch { return undefined; }
}
export function targetKey(target: Target): string { return target.kind === 'main' ? 'main' : `${target.kind}:${target.id}`; }
export function can(data: Workspace, capability: Capability, thread?: Thread): boolean {
  return data.actor === 'commander' || data.commissions.some(c => c.session === data.actor && !c.revoked_at && c.capabilities.includes(capability) && (c.scope.kind === 'company' || (!!thread && c.scope.key === targetKey(thread.target)))) || data.grants.some(g => g.session === data.actor && !g.revoked_at && g.capabilities.includes(capability) && (g.scope.kind === 'company' || (!!thread && g.scope.key === targetKey(thread.target))));
}
export function threadTitle(data: Workspace, thread: Thread): string {
  const frame = latestFrame(data, thread);
  if (frame) return frame.title;
  const first = data.comments.find(c => c.thread === thread.id);
  if (first?.body) return first.body.trim().replace(/\s+/g, ' ').slice(0, 95);
  const target = thread.target;
  if (target.kind === 'task') return data.journal.tasks.find(t => t.id === target.id)?.revisions.at(-1)?.title ?? target.id;
  if (target.kind === 'mission') return data.journal.missions.find(m => m.id === target.id)?.revisions.at(-1)?.title ?? target.id;
  if (target.kind === 'session') return data.sessions.find(s => s.id === target.id)?.label ?? target.id;
  return target.kind === 'main' ? 'Main role' : target.id;
}
export type Submit = (command: Record<string, unknown>, key?: string) => Promise<boolean>;
export interface Critique { required: number; reason: string; exception: string | null }
export interface Disposition { finding: string; decision: string; reason: string; resolution: { reference: string; observation: string }[] }
export interface DispositionRecord { id: string; actor: string; recorded_at: string; dispositions: Disposition[] }
export interface RecordedReview { id: string; proposal: string; recorder: string; provenance: string; context: string; lens: string; verdict: 'pass' | 'block' | 'defer'; complete: boolean; available: boolean; unread: string; evidence: { reference: string; observation: string }[]; findings: { id: string; description: string; evidence: { reference: string; observation: string }[] }[]; dispositions: Disposition[]; disposition_history: DispositionRecord[] }
export interface Proposal { id: string; thread: string; basis: KnowledgeBasis | null; critique: Critique | null; author_context: string; actor: string; title: string; content: string; digest: string; recorded_at: string; current: boolean; review_ready: boolean; reviews: RecordedReview[]; html: string }
export interface Publication { id: string; thread: string; proposal: string; basis: KnowledgeBasis | null; authority: { kind: string; id?: string } | null; title: string; path: string; digest: string; publisher: string; prepared_at: string; state: string; resolved_at: string | null; problem: string | null; head: boolean; current: boolean; observation: string; html: string | null }

export function latestFrame(data: Workspace, thread: Thread): Frame | undefined { return data.frames.filter(f => f.thread === thread.id).at(-1); }
export function sameBasis(a: KnowledgeBasis, b: KnowledgeBasis): boolean { return JSON.stringify(a) === JSON.stringify(b); }
export function isFrameCurrent(data: Workspace, thread: Thread, frame: Frame): boolean {
  if (!sameBasis(frame.basis, thread.basis)) return false;
  const targets = [thread.target, ...frame.links, ...data.interpretations.filter(i => i.thread === thread.id).map(i => ({ kind: i.kind === 'work' ? 'task' : 'mission', id: i.object }))];
  const taskIds = new Set(targets.filter(t => t.kind === 'task').map(t => 'id' in t ? t.id : ''));
  const missionIds = new Set(targets.filter(t => t.kind === 'mission').map(t => 'id' in t ? t.id : ''));
  const tasks = data.journal.tasks.filter(t => taskIds.has(t.id) || missionIds.has(t.mission));
  const objects = new Set([...taskIds, ...missionIds, ...tasks.flatMap(t => [t.id, t.mission])]);
  const recorded = Date.parse(frame.recorded_at);
  if (!Number.isFinite(recorded)) return false;
  return data.journal.entries.filter(e => objects.has(e.receipt.object)).every(e => Date.parse(e.receipt.recorded_at) < recorded);
}
export function actorName(data: Workspace, actor: string | null): string { return actor === 'commander' ? 'You' : data.sessions.find(s => s.id === actor)?.label ?? actor ?? 'No owner'; }
export function parentTitle(data: Workspace, target: Target): string {
  if (target.kind === 'main') return 'Main';
  if (target.kind === 'mission') return data.journal.missions.find(m => m.id === target.id)?.revisions.at(-1)?.title ?? target.id;
  if (target.kind === 'task') return data.journal.tasks.find(t => t.id === target.id)?.revisions.at(-1)?.title ?? target.id;
  if (target.kind === 'session') return actorName(data, target.id);
  return target.id;
}
export function boards(data: Workspace, selectedTarget?: Target): Board[] {
  const items = new Map<string, Board>([['main', { key: 'main', target: { kind: 'main' }, title: 'Main', threads: [] }]]);
  for (const thread of data.threads) {
    const key = targetKey(thread.target);
    if (!items.has(key)) items.set(key, { key, target: thread.target, title: parentTitle(data, thread.target), threads: [] });
    items.get(key)!.threads.push(thread);
  }
  for (const mission of data.journal.missions) {
    const target: Target = { kind: 'mission', id: mission.id };
    const key = targetKey(target);
    if (!items.has(key)) items.set(key, { key, target, title: parentTitle(data, target), threads: [] });
  }
  if (selectedTarget && !items.has(targetKey(selectedTarget))) items.set(targetKey(selectedTarget), { key: targetKey(selectedTarget), target: selectedTarget, title: parentTitle(data, selectedTarget), threads: [] });
  return [...items.values()];
}
export function needsAttention(data: Workspace, thread: Thread): boolean {
  const target = thread.target;
  const task = target.kind === 'task' ? data.journal.tasks.find(t => t.id === target.id) : undefined;
  return data.questions.some(q => q.thread === thread.id && q.current && !q.answer && !q.superseded_by && q.respondent === data.actor)
    || (data.actor === 'commander' && latestFrame(data, thread)?.attention === 'commander')
    || (task?.state.phase === 'reported' && task.revisions.at(-1)?.consumer === data.actor);
}
export function attention(data: Workspace, thread: Thread): string {
  const target = thread.target;
  const task = target.kind === 'task' ? data.journal.tasks.find(t => t.id === target.id) : undefined;
  const questions = data.questions.filter(q => q.thread === thread.id && !q.answer && !q.superseded_by);
  if (questions.some(q => q.current && q.respondent === data.actor)) return 'Your decision';
  if (task?.state.phase === 'reported' && task.revisions.at(-1)?.consumer === data.actor) return 'Your assessment';
  if (questions.some(q => !q.current)) return 'Question needs updating';
  const f = latestFrame(data, thread);
  if (f && !isFrameCurrent(data, thread, f)) return 'New input to consider';
  const publication = data.wiki.publications.find(p => p.thread === thread.id && p.head);
  if (publication && !publication.current) return 'Knowledge needs review';
  if (task && (task.state.phase === 'accepted' || task.state.phase === 'cancelled')) return phaseName[task.state.phase];
  if (!thread.session) return 'Needs an owner';
  if (f?.attention === 'commander') return data.actor === 'commander' ? 'Your attention' : 'Commander attention';
  if (f?.attention === 'main') return 'Main to resolve';
  return task ? phaseName[task.state.phase] : data.delivery.pending.some(p => p.thread === thread.id) ? 'Awaiting a response' : 'Conversation';
}
