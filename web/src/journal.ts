export type Phase = 'ready' | 'running' | 'waiting' | 'reported' | 'accepted' | 'cancelled';
export interface Basis { mission_revision: number; revision: number; generation: number }
export interface Evidence { reference: string; observation: string }
export interface TaskRevision {
  revision: number; mission_revision: number; title: string; requirements: string;
  consumer: string; authority: string; reason: string; actor: string; recorded_at: string;
}
export interface Gate { status: 'pass' | 'fail' | 'not_run'; observation: string }
export interface Report {
  cut?: true;
  id: string; sortie: string; basis: Basis; actor: string;
  outcome: 'delivered' | 'waiting' | 'uncertain'; summary: string;
  resume_when: string | null; evidence: Evidence[]; recorded_at: string;
  /** The commit the report was made at, when the worker recorded one. */
  commit: string | null;
  gate?: Gate | null;
}
export interface Assessment {
  id: string; report: string; basis: Basis; consumer: string; verdict: 'accept' | 'reject';
  summary: string; evidence: Evidence[]; recorded_at: string; cut?: boolean;
}
export interface Task {
  id: string; mission: string; state: { phase: Phase; revision: number; generation: number };
  current_sortie: string | null; latest_report: string | null; reference: string | null;
  revisions: TaskRevision[]; sorties: { id: string; owner: string; basis: Basis; recorded_at: string }[];
  reports: Report[]; assessments: Assessment[];
}
export interface Original { id: string; role: string; timestamp: string; origin?: string; content: { type: string; text?: string }[]; record: unknown }
export interface MissionRevision {
  revision: number; title: string; intent: string; actor: string; recorded_at: string;
  source: { session: string; event: string; snapshot: string };
  original: Original; before: Original[]; after: Original[];
  /** The later text of the cited message, when its author amended it after the text this revision cites. */
  amended?: { message: string; id: string; at: string; digest: string };
}
export interface Journal {
  schema: 'ac.journal.v1'; store: string; observed_at: string;
  missions: { id: string; revisions: MissionRevision[] }[];
  tasks: Task[];
  entries: { sequence: number; request: { key: string; actor: string; command: Record<string, unknown> }; receipt: { object: string; recorded_at: string } }[];
}
