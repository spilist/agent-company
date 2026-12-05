import type { Basis, Journal, Task } from './journal.ts';

export interface Session { id: string; engine: 'codex' | 'claude'; provider_session: string; label: string; registered_at: string }
export interface Comment { sequence: number; id: string; task: string; actor: string; body: string; recorded_at: string; acknowledged_by: string[] }
export interface Workspace {
  schema: 'ac.workspace.v1'; journal: Journal; sessions: Session[];
  threads: { task: string; session: string }[]; comments: Comment[]; wiki: { proposals: Proposal[]; publications: Publication[] };
}
export interface Submission { key: string; command: Record<string, unknown> }
export function basis(task: Task): Basis {
  return { mission_revision: task.revisions.at(-1)!.mission_revision, revision: task.state.revision, generation: task.state.generation };
}
export const phaseName = { ready: 'Waiting for session', running: 'In progress', waiting: 'Waiting on a condition', reported: 'Needs your review', accepted: 'Complete', cancelled: 'Cancelled' };
export function safeLink(value: string): string | undefined {
  try { const url = new URL(value); return ['https:', 'http:'].includes(url.protocol) ? url.href : undefined; }
  catch { return undefined; }
}

export type Submit = (command: Record<string, unknown>, key?: string) => Promise<boolean>;
export interface Proposal { id: string; task: string; expected: Basis; report: string; previous: string | null; actor: string; title: string; content: string; digest: string; recorded_at: string; current: boolean; html: string }
export interface Publication { id: string; task: string; proposal: string; expected: Basis; report: string; previous: string | null; title: string; path: string; digest: string; publisher: string; prepared_at: string; state: string; resolved_at: string | null; problem: string | null; head: boolean; current: boolean; observation: string; html: string | null }
