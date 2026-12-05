import type { Basis, Journal, Task } from './journal.ts';

export interface Session { id: string; engine: 'codex' | 'claude'; provider_session: string; label: string; registered_at: string }
export interface Source { session: string; event: string; snapshot: string }
export interface Comment { sequence: number; id: string; thread: string; actor: string; body: string; recorded_at: string; source: Source; acknowledged_by: string[] }
export type Target = { kind: 'task' | 'mission' | 'session'; id: string } | { kind: 'main' } | { kind: 'document'; id: string; reference: string; version: string; anchor: string | null };
export interface Coverage { last_message: string | null; count: number; digest: string }
export interface KnowledgeBasis { context_revision: number; coverage: Coverage; previous: string | null; task: { expected: Basis; report: string | null } | null; mission_revision: number | null }
export interface Thread { id: string; target: Target; revision: number; generation: number; session: string | null; coverage: Coverage; basis: KnowledgeBasis }
export type Capability = 'create' | 'work' | 'manage' | 'assess' | 'publish';
export interface Grant { id: string; issuer: string; session: string; scope: { kind: 'company' } | { kind: 'target'; key: string }; capabilities: Capability[]; source: Source; reason: string; recorded_at: string; revoked_at: string | null; revocation_reason: string | null }
export interface Workspace {
  schema: 'ac.workspace.v2'; actor: string; journal: Journal; sessions: Session[]; grants: Grant[];
  threads: Thread[]; comments: Comment[]; wiki: { proposals: Proposal[]; publications: Publication[] };
  delivery: { attempts: DeliveryAttempt[]; connectors: Connector[]; pending: { thread: string; session: string; count: number; blocked_by: string | null }[] };
}
export interface Connector { session: string; provider_session: string; availability: 'idle' | 'busy' | 'question' | 'unavailable'; detail: string; observed_at: string }
export interface DeliveryAttempt { id: string; thread: string; session: string; provider_session: string; generation: number; messages: { id: string; digest: string }[]; digest: string; created_at: string; phase: 'uncertain' | 'submitted' | 'received' | 'stale' | 'retryable'; current: boolean; messages_received: boolean; native_id: string | null; submitted_at: string | null; received_at: string | null; problem: string | null; recovery: { actor: string; recorded_at: string; non_submission: { reference: string; observation: string }; quiescence: { reference: string; observation: string } } | null }
export interface Submission { key: string; command: Record<string, unknown> }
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
  return data.actor === 'commander' || data.grants.some(g => g.session === data.actor && !g.revoked_at && g.capabilities.includes(capability) && (g.scope.kind === 'company' || (!!thread && g.scope.key === targetKey(thread.target))));
}
export function threadTitle(data: Workspace, thread: Thread): string {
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
