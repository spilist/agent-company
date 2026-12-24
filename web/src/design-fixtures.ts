// Sample records for the specimen page at /agent-company/design/. Nothing here is read from a store or sent to one.
import { AGENTS } from '../../vendor/overlord/web/src/design-agents';
import type { State } from './goals.ts';
import type { Comment, Condition, Draft, KnowledgeBasis, Machine, Outbox, Question, Square, Thread, Workspace } from './workspace.ts';

const at = (minute: number) => `2026-12-09T09:${String(minute).padStart(2, '0')}:00.000Z`;
const source = { session: 'atlas', event: 'atlas', snapshot: 'atlas' };
const basis = (count: number): KnowledgeBasis => ({ context_revision: 1, coverage: { last_message: null, count, digest: 'atlas' }, previous: null, task: null, mission_revision: null });
const thread = (id: string, label: string, needs_me: boolean, count: number, frame: boolean | null = null): Thread => ({ id, target: { kind: 'session', id: 'atlas' }, revision: 1, generation: 0, session: 'atlas-owner', route_role: null, coverage: basis(count).coverage, basis: basis(count), status: { state: 'open', label, needs_me, also_needs_me: false }, interpretation: frame === null ? null : { frame: `${id}-frame`, current: frame } });
const comment = (sequence: number, thread: string, actor: string, body: string, mark: Comment['mark'] = 'covered', more: Partial<Comment> = {}): Comment => ({ sequence, id: `atlas-comment-${sequence}`, thread, actor, body, recorded_at: at(sequence), source, acknowledged_by: actor === 'commander' ? ['atlas-owner'] : [], images: [], report: null, report_commit: null, mark, ...more });
const question = (sequence: number, state: Question['state'], options: string[] = []): Question => ({ id: `atlas-comment-${sequence}`, thread: 'atlas-decision', actor: 'atlas-owner', basis: basis(2), response_basis: basis(2), body: '', options, respondent: state === 'waiting' ? 'atlas-judge' : 'commander', affects: [], supersedes: null, recorded_at: at(sequence), answer: state === 'answered' ? 'atlas-answer' : null, superseded_by: null, current: state !== 'answered', state });
const condition = (subject: string, level: Condition['level'], summary: string, occurrence: Condition['occurrence'] = null): Condition => ({ session: 'atlas-watch', subject, level, reported: level, stale: false, summary, since: at(1), observed_at: at(30), valid_seconds: 600, occurrence });

export const ATLAS_THREADS = { decision: 'atlas-decision', plain: 'atlas-plain' };
export const ATLAS_DRAFT: Draft = { id: 'atlas-draft', revision: 1, command: { operation: 'comment', thread: 'atlas-decision', body: 'Written and not yet sent: keep the installer log.' }, written_at: at(20), revised_at: at(20) };
export const ATLAS_QUESTION_STATES: Question['state'][] = ['yours', 'waiting', 'stale', 'answered'];
const ATLAS_REPOSITORIES: Workspace['repositories'] = [
    { slug: 'ac', remote: ['git', 'github.com:spilist/agent-company.git'].join('@'), actor: 'upgrade', reason: 'The home repository', recorded_at: at(0), checkout: true, areas: [{ id: 'company', name: '중대' }, { id: 'board', name: '화이트보드' }] },
    { slug: 'overlord', remote: null, actor: 'commander', reason: 'The terminals of every machine', recorded_at: at(5), checkout: true, areas: [] },
];
const ATLAS_LONG_TITLE = '첫 사용자가 도움 없이 설치를 마치고 첫 요청을 보낼 수 있을 때까지 막히는 곳을 모두 찾아 고치고 다시 확인하기';
const ATLAS_MARKDOWN = `## 원인

**경로 조회**가 실패했습니다. 다운로드는 정상입니다.

1. \`~/.local/bin\`이 \`PATH\`에 없습니다.
2. 설치 프로그램이 이를 알리지 않습니다.
   - macOS와 Linux 모두 같습니다.

> The log says only "not found".

\`\`\`sh
installer --prefix "$HOME/.local" --log /var/log/a-very-long-file-name-that-does-not-fit-a-phone-screen.log
\`\`\`

| Host | Result |
| --- | --- |
| build-workstation | failed |
| travel-laptop | unknown |`;
export const ATLAS: Workspace = {
  schema: 'ac.workspace.v3', actor: 'commander',
  waiting: [{ kind: 'work', mission: 'atlas-goal', task: 'atlas-task-2', session: 'commander', thread: null, title: 'Decide the scope of the repair', phase: 'reported', standing: 'Reported · waiting for your judgement' }],
  journal: { schema: 'ac.journal.v1', store: 'atlas', observed_at: at(30), missions: [], tasks: [] },
  sessions: [{ id: 'atlas-owner', engine: 'agent', provider_session: 'atlas-owner', label: 'owner on atlas', registered_at: at(0) }, { id: 'atlas-judge', engine: 'agent', provider_session: 'atlas-judge', label: 'judge on atlas', registered_at: at(0) }, { id: 'atlas-watch', engine: 'watch', provider_session: 'atlas:watch', label: 'Checks on atlas', registered_at: at(0) }],
  grants: [], commissions: [], interpretations: [], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] },
  frames: [
    { id: 'atlas-decision-frame', thread: 'atlas-decision', actor: 'atlas-owner', basis: basis(2), title: 'First use, without the friction', summary: 'Own the installation journey and keep responding to new cases.', next: 'Inspect the real caller and verify the cause.', attention: 'commander', links: [], evidence: [], recorded_at: at(4) },
    { id: 'atlas-aged-frame', thread: 'atlas-aged', actor: 'atlas-owner', basis: basis(1), title: 'Release notes before Friday', summary: 'Collect what changed since the last tag.', next: 'Read the merged pull requests.', attention: 'owner', links: [], evidence: [], recorded_at: at(8) },
  ],
  threads: [thread('atlas-decision', 'Needs you', true, 4, true), thread('atlas-aged', 'New input', false, 3, false), thread('atlas-plain', 'Open', false, 1), thread('atlas-done', 'Accepted', false, 6)],
  comments: [
    comment(1, 'atlas-decision', 'commander', '첫 사용이 내 도움 없이 되게 해 주세요. Make first use work without my help.', 'covered', { amended: { id: 'atlas-amend', at: at(2), digest: 'atlas', original: 'Make first use work.' } }),
    comment(3, 'atlas-decision', 'atlas-owner', 'I read the installer log. The failure is in the path lookup, not the download.'),
    comment(5, 'atlas-decision', 'atlas-owner', 'Which scope is reserved for this observation?', 'recent'),
    comment(4, 'atlas-decision', 'atlas-owner', ATLAS_MARKDOWN),
    comment(6, 'atlas-decision', 'commander', 'One more constraint: the proxy must stay on.', 'uncovered'),
    comment(7, 'atlas-aged', 'commander', 'Check the release notes before Friday.'),
    comment(9, 'atlas-plain', 'commander', 'A short note.'),
    comment(10, 'atlas-done', 'commander', 'Rename the worker branch after merge and confirm the slot is released.'),
  ],
  questions: [{ ...question(5, 'yours', ['Installation only', 'Whole first use']), body: 'Which scope is reserved for this observation?' }],
  decisions: [{ question: 'atlas-comment-5', thread: 'atlas-decision', goal: 'atlas-goal', repository: 'ac' }],
  goals: [
    { mission: 'atlas-goal', repository: 'ac', title: 'First use works', closed: false, met: 1, dropped: 0, untouched: false, work: [
      { task: 'atlas-task-1', repository: 'ac', title: 'Observe the installation journey', judge: 'atlas-judge', phase: 'running', label: 'Running', standing: 'Running', undecided: false, conditions: [{ text: 'The first line of what is asked', square: 'unmet' }, { text: 'The second line of what is asked', square: 'unmet' }] },
      { task: 'atlas-task-2', repository: 'ac', title: 'Decide the scope of the repair', judge: 'commander', phase: 'reported', label: 'Reported', standing: 'Reported · waiting for your judgement', undecided: true, conditions: [{ text: 'The first line of what is asked', square: 'undecided' }] },
      { task: 'atlas-task-3', repository: 'ac', title: 'Keep the failed caller', judge: 'atlas-judge', phase: 'accepted', label: 'Accepted', standing: 'Accepted', undecided: false, conditions: [{ text: 'The first line of what is asked', square: 'met' }] }] },
    { mission: 'atlas-goal-new', repository: 'overlord', title: ATLAS_LONG_TITLE, closed: false, met: 0, dropped: 0, untouched: true, work: [{ task: 'atlas-task-4', repository: 'overlord', title: 'Take the tokens', judge: 'atlas-judge', phase: 'ready', label: 'Ready for pickup', standing: 'Ready for pickup', undecided: false, conditions: [{ text: 'The first line of what is asked', square: 'unmet' }, { text: 'The second line of what is asked', square: 'unmet' }] }] },
    { mission: 'atlas-goal-done', repository: 'ac', title: 'Addresses survive reload', closed: true, met: 2, dropped: 1, untouched: false, work: [] },
  ],
  repositories: ATLAS_REPOSITORIES,
  links: [{ group: 'Whiteboards', repository: 'ac', title: 'First use works', text: 'A goal and its conversations', board: 'mission:atlas-goal', page: null, path: null }, { group: 'Pages', repository: null, title: 'Design atlas', text: 'What each sign means, and every part of the board in its states', board: null, page: 'design', path: null }, { group: 'Designs', repository: 'ac', title: 'End Picture', text: 'The end picture of ac as one web product.', board: null, page: null, path: '/docs/design/End Picture.md' }],
  boards: { no_area: { goals: 3, threads: 4 }, list: [
    { key: 'mission:atlas-goal', kind: 'goal', repository: 'ac', title: 'First use works', threads: ['atlas-decision', 'atlas-aged'], goals: [], readings: [] },
    { key: 'mission:atlas-goal-new', kind: 'goal', repository: 'overlord', title: 'The board reads as one product with overlord', threads: [], goals: [], readings: [] },
    { key: 'area:ac:company', kind: 'area', repository: 'ac', title: '중대', threads: [], goals: [], readings: ['deployment', 'runner', 'main branch', 'disk'] },
    { key: 'area:ac:board', kind: 'area', repository: 'ac', title: '화이트보드', threads: [], goals: [], readings: [] },
    { key: 'other', kind: 'other', repository: null, title: 'Everything else', threads: ['atlas-plain', 'atlas-done'], goals: [], readings: [] },
    { key: 'mission:atlas-goal-done', kind: 'goal', repository: 'ac', title: 'Addresses survive reload', threads: [], goals: [], readings: [] },
  ] },
  delivery: { attempts: [{ id: 'atlas-attempt', thread: 'atlas-decision', session: 'atlas-owner', provider_session: 'atlas-owner', generation: 0, messages: [{ id: 'atlas-comment-6', digest: 'atlas' }], sent_at: at(6), seen_at: null }], receivers: [], pending: [] },
  wip: { max_open_goals: 5, open_goals: 2, full: false },
  retro: { time_kst: '09:00', period_hours: 24, latest: { id: 'retro-20261211', thread: 'retro-20261211-thread', window_start: '2026-12-10T00:00:00Z', window_end: '2026-12-11T00:00:00Z', next_proposal: '다음 회고는 09:00(KST)로 유지하고 주기를 24시간으로 유지하는 것을 제안합니다.' } },
  conditions: [
    condition('deployment', 'attention', 'waiting 70 minutes', { id: 1, kind: 'condition', cause: 'attention', began_at: at(1), placement: 'owner', state: 'told owner on atlas', told: 'atlas-owner' }),
    condition('runner', 'unknown', ''), { ...condition('backup', 'unknown', 'last copy 3 days ago'), reported: 'ok', stale: true }, condition('main branch', 'ok', ''), condition('disk', 'ok', '61% used'),
  ],
};
export const ATLAS_NOW = Date.parse('2026-12-11T12:42:00.000Z');
const waiting = (id: string, thread: string, recorded_at: string, body: string, options: string[]): Question => ({ ...question(5, 'yours', options), id, thread, recorded_at, body });
const sampleName = ({ agent }: { agent: string }): [name: string, label: string] => [agent, agent[0]!.toUpperCase() + agent.slice(1)];
const first = sampleName(AGENTS[0]), second = sampleName(AGENTS[1]);
type SampleAgent = [name: string, label: string, availability: string, profile?: Machine['agents'][number]['profile']];
function sampleMachine(host: string, age: number, agents: SampleAgent[], load?: number): Machine {
  const checked_at = ATLAS_NOW - age, fresh = age < 1_200_000;
  return { host, local: host === 'build-workstation', fresh, checked_at,
    facts: { observed_at: checked_at, fresh, mobility: load ? 'fixed' : 'portable', power: null, charging: null, intent: 'absent', server: null, load_per_mille: load, cpus: 36 },
    agents: agents.map(([name, label, availability, profile = 'recognized']) => ({ name, label, availability: fresh ? availability : 'Stale or clock mismatch', profile, pickup: 'off', last: null, test: null })) };
}
export const ATLAS_MACHINES: Workspace = {
  ...ATLAS,
  seat: { enabled: true, reason: null, skip: [], version: 0, machines: [
    sampleMachine('build-workstation', 240_000, [['pi', 'Pi', 'Skipped'], [...second, 'Quota exhausted'], [...first, 'Fit'], ['opencode', 'OpenCode', 'Fit'], ['agy', 'agy', 'Fit'], ['muse', 'Muse', 'Quota unknown']], 430),
    sampleMachine('design-studio-macbook-pro-16', 420_000, [[...second, 'Quota exhausted'], [...first, 'Fit', 'login_required'], ['agy', 'agy', 'CLI not found', 'missing']]),
    sampleMachine('travel-laptop', 4 * 86_400_000, [[...second, 'Fit'], [...first, 'Fit']]),
    sampleMachine('spare-mini', 9 * 3_600_000, [['pi', 'Pi', 'Fit'], [...second, 'Fit']]),
  ] },
};
const resets = (hours: number) => Math.floor(ATLAS_NOW / 1000 + hours * 3600);
export const ATLAS_LIMITS = {
  updated_at: ATLAS_NOW,
  accounts: [
    { id: '0', provider: 'google', cli: 'agy', source: 'Local', current: true, updated_at: ATLAS_NOW - 420_000, windows: [{ label: '5h', remaining: 91.2, resets_at: resets(4.3) }, { label: '7d', remaining: 43.46061944961548, resets_at: resets(53) }] },
    { id: '1', provider: second[0], cli: second[0], number: 1, source: 'Local', current: true, updated_at: ATLAS_NOW - 420_000, banked: 2, banked_expiries: [resets(121), resets(300)], windows: [{ label: '5h', remaining: 62, resets_at: resets(2.4) }, { label: '7d', remaining: 0, resets_at: resets(77) }] },
    { id: '2', provider: second[0], cli: second[0], number: 2, source: 'Shared', current: false, updated_at: ATLAS_NOW - 5 * 3_600_000, windows: [{ label: '7d', remaining: 71, resets_at: resets(100) }] },
    { id: '3', provider: first[0], cli: first[0], number: 1, source: 'Local', current: true, updated_at: ATLAS_NOW - 420_000, windows: [{ label: '5h', remaining: 78, resets_at: resets(1.2) }, { label: '7d', remaining: 29, resets_at: resets(110) }] },
    { id: '4', provider: 'go', cli: 'opencode', source: 'Local', current: true, updated_at: ATLAS_NOW - 420_000, windows: [{ label: '5h', remaining: 100, resets_at: resets(5) }, { label: '7d', remaining: 88, resets_at: resets(130) }, { label: 'month', remaining: 64, resets_at: resets(410) }] },
    { id: '5', provider: 'muse', cli: 'muse', source: 'Local', current: false, updated_at: ATLAS_NOW - 420_000, windows: [], error: 'Local collection failed' },
  ],
  credits: [{ host: 'build-workstation', cli: 'pi', checked_at: ATLAS_NOW - 240_000, fresh: true, observed_at: ATLAS_NOW - 240_000, error: null, snapshot: {
    currency: 'USD', balance_micros: 181_202_951, credit_limit_micros: null, available_balance_micros: 181_202_951, model_credits: [], key_status: 'active', suspension_reason: null, spending_limit: null } }],
};
const pane = (n: number, agent: string, state: string) => ({ pane: `%${n}`, target: `work:${n}.0`, agent, cwd: '/work/project', state, pending_questions: 0 });
export const ATLAS_HOSTS = [
  { name: 'build-workstation', sessions: [pane(1, first[0], 'working'), pane(2, first[0], 'working'), pane(3, first[0], 'working'), pane(4, second[0], 'working'), pane(5, 'opencode', 'working'), pane(6, second[0], 'needs_you'), pane(7, 'shell', 'working')] },
  { name: 'design-studio-macbook-pro-16', sessions: [pane(1, first[0], 'idle'), pane(2, 'shell', 'idle')] },
  { name: 'travel-laptop', sessions: null },
  { name: 'spare-mini', sessions: null },
];

export const ATLAS_STACK: Workspace = {
  ...ATLAS,
  seat: { enabled: true, failing: 'act', skip: [], version: 0, machines: [], reason: `every task after: ${first[0]} on build-workstation: no matching login: the account that was signed in has no allowance left until Friday, ${second[0]} on design-studio-macbook-pro-16: the command ended with exit status 1 before it printed a session name, and opencode: /usr/local/bin/opencode: No such file or directory` },
  home: { promises: [], goals: [], installed: null, machines: ['build-workstation · 5 working, 1 idle', 'travel-laptop · unknown since yesterday'], requests: ['atlas-long', 'atlas-plain'], requests_more: 0,
    blocked: [
      { mission: 'atlas-goal', goal_title: 'First use works', task: 'atlas-task-5', title: ATLAS_LONG_TITLE, thread: 'atlas-long', state: 'stopped', reason: 'its terminal has a question open: Do you want to allow this command to change files outside the checkout, now and for the rest of the session?', who: 'atlas-owner', main: false, former: false, since: at(2) },
      { mission: 'atlas-goal', goal_title: 'First use works', task: 'atlas-task-6', title: 'Read the installer log on the laptop', thread: null, state: 'unknown', reason: 'Overlord did not answer, so whether it still runs cannot be read', who: null, main: false, former: false, since: null },
    ],
    stalled: { main_missing: false, wip_full: false, wip_open: 2, wip_limit: 5, conditions_attention: 1, conditions_unknown: 1, conditions_board: 'area:ac:company', attention: ['deployment · waiting 70 minutes'] } },
  goals: ATLAS.goals.map(goal => goal.mission !== 'atlas-goal' ? goal : { ...goal, work: [...goal.work,
    { ...goal.work[0]!, task: 'atlas-task-5', title: ATLAS_LONG_TITLE },
    { ...goal.work[0]!, task: 'atlas-task-6', title: 'Read the installer log on the laptop' }] }),
  frames: [...ATLAS.frames, { ...ATLAS.frames[0]!, id: 'atlas-long-frame', thread: 'atlas-long', title: ATLAS_LONG_TITLE }],
  threads: [...ATLAS.threads, thread('atlas-long', 'Open', false, 1, true)],
  owed_replies: [{ thread: 'atlas-aged', comment: 'atlas-comment-7', session: 'atlas-owner', body: 'Check the release notes before Friday.', recorded_at: at(7) }],
};
export const ATLAS_DECISIONS: [name: string, data: Workspace][] = [
  ['one', ATLAS],
  ['several', { ...ATLAS, waiting: [{ kind: 'needs', thread: 'atlas-done', session: 'commander' }, ...ATLAS.waiting!],
    threads: ATLAS.threads.map(t => t.id === 'atlas-done' ? { ...t, status: { state: 'your_assessment', label: 'Your assessment', needs_me: true, also_needs_me: true } } : t),
    questions: [waiting('atlas-wait-1', 'atlas-aged', '2026-12-09T09:10:00.000Z', '릴리스 노트에 내부 리팩터링도 적습니까, 아니면 사용자가 보는 변화만 적습니까? 금요일 전에 정해져야 합니다.', []), ...ATLAS.questions, waiting('atlas-wait-3', 'atlas-plain', '2026-12-11T12:30:00.000Z', 'Keep the installer log after a successful run?', ['Keep for a week', 'Keep the last three', 'Delete at once'])],
    decisions: [{ question: 'atlas-wait-1', thread: 'atlas-aged', goal: null, repository: null }, ...ATLAS.decisions!, { question: 'atlas-wait-3', thread: 'atlas-plain', goal: 'atlas-goal-new', repository: 'overlord' }] }],
  ['none', { ...ATLAS, waiting: [{ kind: 'needs', thread: 'atlas-decision', session: 'commander' }, ...ATLAS.waiting!], decisions: [] }],
  ['owed', { ...ATLAS_STACK, waiting: [{ kind: 'needs', thread: 'atlas-decision', session: 'commander' }], decisions: [], goals: [] }],
];
export const atlasQuestion = (state: Question['state']): Question => ({ ...question(5, state, state === 'yours' ? ['Installation only', 'Whole first use'] : []), id: `atlas-question-${state}` });
export const atlasOutbox = (items: Draft[]): Outbox => ({ actor: 'commander', connection: 0, writes: new Map(), posted: () => false, items, outgoing: [], failures: {}, locked: null, held: () => false, sending: false, online: true, reason: '', write: () => Promise.resolve(true), revise: () => Promise.resolve(true), remove: () => Promise.resolve(true), hold: () => () => {}, sendAll: () => Promise.resolve() });

export const ATLAS_STATES: [state: State, meaning: string][] = [
  ['stopped', 'A task that cannot go on, or whose report was not verified or cannot land'],
  ['undecided', 'A task with an open question'],
];
export const ATLAS_SQUARES: [square: Square, meaning: string][] = [
  ['met', 'A condition whose task is accepted'],
  ['unmet', 'A condition not met yet, whether its task is ready, running or waiting'],
  ['undecided', 'A condition that waits for a decision'],
  ['dropped', 'A condition whose task was cancelled'],
];
export const ATLAS_SIGNS: [sign: string, look: string, meaning: string][] = [
  ['▲ red', 'need', 'You must look: it stands still until someone acts, or a reading is past its limit'],
  ['▸', 'fact', 'Opens here'],
  ['Underline', 'link', 'Goes to another place'],
  ['Bold', 'name', 'The name of a thing, or what to read first'],
  ['Grey', 'fact', 'A fact about that thing'],
  ['Box', 'box', 'A decision that waits for you, or a note on a whiteboard'],
  ['Dashed box', 'box unsent', 'Your words, written and not sent'],
  ['Pie', '', 'Allowance left in an account'],
  ['Bar', '', 'Load on a machine, or tasks accepted on one day'],
  ['Agent icon', '', 'A worker CLI, drawn once for each session at work'],
];
export const ATLAS_TOKENS: { title: string; tokens: [name: string, role: string][] }[] = [
  { title: 'Surface and ink', tokens: [['--termbg', 'Deepest surface'], ['--bg', 'Page'], ['--row', 'Card, post-it, section heading'], ['--surface', 'Button'], ['--surface-hi', 'Button under the pointer'], ['--line', 'Hairline'], ['--line-strong', 'Frame, input border'], ['--dim', 'Secondary ink'], ['--fg-muted', 'Muted ink'], ['--prose', 'Prose'], ['--fg', 'Primary ink']] },
  { title: 'State', tokens: [['--need', 'Only a person can move this'], ['--need-bg', 'Its surface'], ['--err', 'Something is wrong'], ['--work', 'Met'], ['--sel', 'Selected post-it'], ['--on', 'Pressed toggle'], ['--accent-bg', 'Send'], ['--accent-fg', 'Its ink']] },
];
