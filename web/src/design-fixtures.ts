// Sample records for the specimen page at /agent-company/design/. Nothing here is read from a store or sent to one.
import type { Comment, Condition, Draft, KnowledgeBasis, Outbox, Question, Thread, Workspace } from './workspace.ts';

const at = (minute: number) => `2026-12-09T09:${String(minute).padStart(2, '0')}:00.000Z`;
const source = { session: 'atlas', event: 'atlas', snapshot: 'atlas' };
const basis = (count: number): KnowledgeBasis => ({ context_revision: 1, coverage: { last_message: null, count, digest: 'atlas' }, previous: null, task: null, mission_revision: null });
const thread = (id: string, label: string, needs_me: boolean, count: number, frame: boolean | null = null): Thread => ({ id, target: { kind: 'session', id: 'atlas' }, revision: 1, generation: 0, session: 'atlas-codex', route_role: null, coverage: basis(count).coverage, basis: basis(count), status: { state: 'open', label, needs_me }, interpretation: frame === null ? null : { frame: `${id}-frame`, current: frame } });
const comment = (sequence: number, thread: string, actor: string, body: string, mark: Comment['mark'] = 'covered', more: Partial<Comment> = {}): Comment => ({ sequence, id: `atlas-comment-${sequence}`, thread, actor, body, recorded_at: at(sequence), source, acknowledged_by: actor === 'commander' ? ['atlas-codex'] : [], images: [], mark, ...more });
const question = (sequence: number, state: Question['state'], options: string[] = []): Question => ({ id: `atlas-comment-${sequence}`, thread: 'atlas-decision', actor: 'atlas-codex', basis: basis(2), response_basis: basis(2), body: '', options, respondent: state === 'waiting' ? 'atlas-claude' : 'commander', affects: [], supersedes: null, recorded_at: at(sequence), answer: state === 'answered' ? 'atlas-answer' : null, superseded_by: null, current: state !== 'answered', state });
const condition = (subject: string, level: Condition['level'], summary: string, occurrence: Condition['occurrence'] = null): Condition => ({ session: 'atlas-watch', subject, level, reported: level, stale: false, summary, since: at(1), observed_at: at(30), valid_seconds: 600, occurrence });

export const ATLAS_THREADS = { decision: 'atlas-decision', plain: 'atlas-plain' };
export const ATLAS_DRAFT: Draft = { id: 'atlas-draft', revision: 1, command: { operation: 'comment', thread: 'atlas-decision', body: 'Written and not yet sent: keep the installer log.' }, written_at: at(20), revised_at: at(20) };
export const ATLAS_QUESTION_STATES: Question['state'][] = ['yours', 'waiting', 'stale', 'answered'];
export const ATLAS: Workspace = {
  schema: 'ac.workspace.v3', actor: 'commander',
  journal: { schema: 'ac.journal.v1', store: 'atlas', observed_at: at(30), missions: [], tasks: [], entries: [] },
  sessions: [{ id: 'atlas-codex', engine: 'codex', provider_session: 'atlas-codex', label: 'codex on atlas', registered_at: at(0) }, { id: 'atlas-claude', engine: 'claude', provider_session: 'atlas-claude', label: 'claude on atlas', registered_at: at(0) }, { id: 'atlas-watch', engine: 'watch', provider_session: 'atlas:watch', label: 'Checks on atlas', registered_at: at(0) }],
  grants: [], commissions: [], interpretations: [], wiki: { proposals: [], publications: [] },
  frames: [
    { id: 'atlas-decision-frame', thread: 'atlas-decision', actor: 'atlas-codex', basis: basis(2), title: 'First use, without the friction', summary: 'Own the installation journey and keep responding to new cases.', next: 'Inspect the real caller and verify the cause.', attention: 'commander', links: [], evidence: [], recorded_at: at(4) },
    { id: 'atlas-aged-frame', thread: 'atlas-aged', actor: 'atlas-codex', basis: basis(1), title: 'Release notes before Friday', summary: 'Collect what changed since the last tag.', next: 'Read the merged pull requests.', attention: 'owner', links: [], evidence: [], recorded_at: at(8) },
  ],
  threads: [thread('atlas-decision', 'Needs you', true, 4, true), thread('atlas-aged', 'New input', false, 3, false), thread('atlas-plain', 'Open', false, 1), thread('atlas-done', 'Accepted', false, 6)],
  comments: [
    comment(1, 'atlas-decision', 'commander', '첫 사용이 내 도움 없이 되게 해 주세요. Make first use work without my help.', 'covered', { amended: { id: 'atlas-amend', at: at(2), digest: 'atlas', original: 'Make first use work.' } }),
    comment(3, 'atlas-decision', 'atlas-codex', 'I read the installer log. The failure is in the path lookup, not the download.'),
    comment(5, 'atlas-decision', 'atlas-codex', 'Which scope is reserved for this observation?', 'recent'),
    comment(6, 'atlas-decision', 'commander', 'One more constraint: the proxy must stay on.', 'uncovered'),
    comment(7, 'atlas-aged', 'commander', 'Check the release notes before Friday.'),
    comment(9, 'atlas-plain', 'commander', 'A short note.'),
    comment(10, 'atlas-done', 'commander', 'Rename the worker branch after merge and confirm the slot is released.'),
  ],
  questions: [{ ...question(5, 'yours', ['Installation only', 'Whole first use']), body: 'Which scope is reserved for this observation?' }],
  goals: [
    { mission: 'atlas-goal', title: 'First use works', closed: false, met: 1, dropped: 0, untouched: false, work: [
      { task: 'atlas-task-1', title: 'Observe the installation journey', judge: 'atlas-claude', phase: 'running', label: 'Running', standing: 'Running', undecided: false },
      { task: 'atlas-task-2', title: 'Decide the scope of the repair', judge: 'commander', phase: 'reported', label: 'Reported', standing: 'Reported · waiting for your judgement', undecided: true },
      { task: 'atlas-task-3', title: 'Keep the failed caller', judge: 'atlas-claude', phase: 'accepted', label: 'Accepted', standing: 'Accepted', undecided: false }] },
    { mission: 'atlas-goal-new', title: 'The board reads as one product with overlord', closed: false, met: 0, dropped: 0, untouched: true, work: [{ task: 'atlas-task-4', title: 'Take the tokens', judge: 'atlas-claude', phase: 'ready', label: 'Ready for pickup', standing: 'Ready for pickup', undecided: false }] },
    { mission: 'atlas-goal-done', title: 'Addresses survive reload', closed: true, met: 2, dropped: 1, untouched: false, work: [] },
  ],
  delivery: { attempts: [{ id: 'atlas-attempt', thread: 'atlas-decision', session: 'atlas-codex', provider_session: 'atlas-codex', generation: 0, messages: [{ id: 'atlas-comment-6', digest: 'atlas' }], sent_at: at(6), seen_at: null }], receivers: [], pending: [] },
  conditions: [
    condition('deployment', 'attention', 'waiting 70 minutes', { id: 1, kind: 'condition', cause: 'attention', began_at: at(1), placement: 'owner', state: 'told codex on atlas', told: 'atlas-codex' }),
    condition('runner', 'unknown', ''), condition('main branch', 'ok', ''), condition('disk', 'ok', '61% used'),
  ],
};
export const atlasQuestion = (state: Question['state']): Question => ({ ...question(5, state, state === 'yours' ? ['Installation only', 'Whole first use'] : []), id: `atlas-question-${state}` });
export const atlasOutbox = (items: Draft[]): Outbox => ({ items, locked: null, sending: false, online: true, reason: '', write: () => Promise.resolve(true), revise: () => Promise.resolve(true), remove: () => Promise.resolve(true), hold: () => () => {}, sendAll: () => Promise.resolve() });

export const ATLAS_TOKENS: { title: string; tokens: [name: string, role: string][] }[] = [
  { title: 'Surface and ink', tokens: [['--termbg', 'Deepest surface'], ['--bg', 'Page'], ['--row', 'Post-it, input bar'], ['--surface', 'Button'], ['--surface-hi', 'Button under the pointer'], ['--line', 'Hairline'], ['--line-strong', 'Frame, input border'], ['--dim', 'Secondary ink'], ['--fg-muted', 'Muted ink'], ['--prose', 'Prose'], ['--fg', 'Primary ink']] },
  { title: 'State', tokens: [['--need', 'Needs a person'], ['--need-bg', 'Its surface'], ['--err', 'Problem'], ['--work', 'Link, selection, written and unsent'], ['--ind-check', 'Not yet covered'], ['--ind-work', 'Done'], ['--sel', 'Selected post-it'], ['--on', 'Pressed toggle'], ['--accent-bg', 'Send'], ['--accent-fg', 'Its ink']] },
];
