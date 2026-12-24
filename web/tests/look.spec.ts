import { test, expect, type Browser, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { pickup, rowsOf, tallyOf } from '../src/goals.ts';
import { carry } from '../src/boardScope.ts';
import { clock } from '../src/workspace.ts';
import type { First, HomeBlock, Workspace } from '../src/workspace.ts';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { lstat, mkdir, readdir, readFile, readlink, symlink, stat } from 'node:fs/promises';
import { join, resolve } from 'node:path';

const binary = resolve('../target/debug/ac');
const assets = resolve('dist/workspace');

/** Hash stored files including WAL, record link targets and check the transient WAL index by size. */
async function digest(root: string): Promise<string[]> {
  const found: [string, string][] = [];
  async function walk(dir: string) {
    for (const entry of (await readdir(dir)).sort()) {
      const path = join(dir, entry);
      const info = await lstat(path);
      if (info.isDirectory()) await walk(path);
      else if (info.isSymbolicLink()) found.push([path.slice(root.length), `-> ${await readlink(path)}`]);
      else if (info.isFile() && dir === root && entry === 'journal.sqlite3-shm') found.push([path.slice(root.length), `size=${info.size}`]);
      else if (info.isFile()) found.push([path.slice(root.length), createHash('sha256').update(await readFile(path)).digest('hex')]);
    }
  }
  await walk(root);
  return found.sort().map(([name, hash]) => `${name}:${hash}`);
}

/** Seeded history: a goal with two tasks and numbered conditions, plus the goal's conversation. */
async function company(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll();
  const source = (await f.state()).comments[0].source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object;
  const work = async (title: string, requirements: string) => f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goal, mission_revision: 1, title, requirements, consumer: 'fixture-claude', session: null });
  await work('Observe the journey', '1. The failed caller is kept.\n2. The cause is named.');
  await work('Repair the cause', 'The repair is verified.');
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  await page.goto(`${f.origin}/agent-company/`);
}

test('look captures the installed build on a disposable copy and preserves stored data', async ({ page }) => {
  test.setTimeout(240000);
  const f = new Fixture();
  try {
    await f.start();
    await company(f, page);
    await f.stop();
    // Install the build the test just built, the way upgrade does: runtime/current/ac + workspace.
    const current = join(f.store, 'runtime', 'current');
    await mkdir(current, { recursive: true });
    await symlink(binary, join(current, 'ac'));
    await symlink(assets, join(current, 'workspace'));
    const out = join(f.directory, 'captured');
    const before = await digest(f.store);
    const look = execFileSync(binary, ['workspace', 'look', f.store, out], { encoding: 'utf8', cwd: resolve('..'), env: { ...process.env, AC_REPOSITORIES: f.repositories() } });
    expect(look).toContain('Captured into');
    expect(await digest(f.store)).toEqual(before);
    const files = await readdir(out);
    const photos = files.filter(name => name.endsWith('.png')).sort();
    expect(photos).toEqual(['files-1280x800.png', 'files-390x844-touch.png', 'goal-board-1280x800.png', 'goal-board-390x844-touch.png', 'level0-1280x800.png', 'level0-390x844-touch.png', 'links-1280x800.png', 'links-390x844-touch.png', 'postit-1280x800.png', 'postit-390x844-touch.png', 'repository-1280x800.png', 'repository-390x844-touch.png']);
    for (const name of photos) expect((await stat(join(out, name))).size, name).toBeGreaterThan(1000);
    const rules = JSON.parse(await readFile(join(out, 'rules.json'), 'utf8')) as { screens: { screen: string; size: string; rules: { rule: string; pass: boolean; actual: string }[] }[] };
    expect(rules.screens).toHaveLength(12);
    for (const screen of rules.screens) {
      const image = await readFile(join(out, `${screen.screen}-${screen.size}.png`));
      expect(image.subarray(1, 4).toString(), `${screen.screen} is a PNG`).toBe('PNG');
      for (const rule of screen.rules) expect(rule.pass, `${screen.screen} ${screen.size} ${rule.rule}: ${rule.actual}`).toBe(true);
    }
    expect(await readFile(join(out, 'rules.md'), 'utf8')).toContain('- pass squares-only');
  } finally {
    await f.close();
  }
});

const PHONE = { width: 390, height: 844 }, DESK = { width: 1280, height: 800 };
const LONG = 'main repairs the shared build and names the commit that this task must merge before it runs the full check again';

function rows(mission: string, count: number): HomeBlock[] {
  return Array.from({ length: count }, (_, n) => ({
    mission, task: `ws-row-${n}-task`, title: `Task ${n} with a title that is too long for one line on a phone`, thread: null,
    state: n >= 4 && n < 8 ? 'stopped' : n === 2 ? 'unknown' : 'waiting',
    reason: n >= 4 && n < 8 ? `restart limit reached · ws-row-${n}-task` : n === 2 ? 'Overlord did not answer' : n === 24 ? `24 ${LONG} ${UNBROKEN}` : `${n} ${LONG}`,
    who: n === 24 ? NAME : null, main: false, former: false, since: '2026-12-20T00:00:00Z',
  }));
}

function stop(state: Workspace, blocked: NonNullable<Workspace['home']>['blocked'], ready = 0) {
  if (state.home) { state.home.blocked = blocked; Object.assign(state.home.goals[0]!, { open: blocked.length + 2 + ready, ready, undecided: 0, waiting: blocked.filter(b => b.state === 'waiting').length, check: undefined }); state.home.stalled.wip_full = true; }
  const card = state.goals[0];
  if (card?.work) card.work = [...blocked, ...rows(card.mission, 2).map(row => ({ ...row, task: `${row.task}-running`, state: 'running' })), ...rows(card.mission, ready).map(row => ({ ...row, task: `${row.task}-ready`, state: 'ready', reason: '' }))].map(row => ({ task: row.task, title: row.title, repository: 'ac', judge: 'main', phase: row.state === 'running' || row.state === 'unknown' ? 'running' : row.state === 'waiting' ? 'waiting' : 'ready', label: '', standing: '', undecided: false, conditions: [], why: row.reason })) as unknown as typeof card.work;
}

async function goal(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Show me why work does not move.');
  await f.enroll();
  const source = (await f.state()).comments[0].source;
  const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'Work moves', intent: 'Visible.', source, reason: 'Interpret the request.' })).result.object as string;
  await f.receiverRecorded();
  return mission;
}

async function patched(browser: Browser, f: Fixture, viewport: typeof PHONE, change: (state: Workspace) => void) {
  const context = await browser.newContext({ viewport });
  const page = await context.newPage();
  await page.route('**/api/state', async route => {
    const headers = { ...route.request().headers() };
    delete headers['if-none-match'];
    const response = await route.fetch({ headers });
    if (response.status() !== 200) return route.fulfill({ response });
    const state = await response.json();
    change(state);
    return route.fulfill({ json: state });
  });
  await f.openAuthenticated(page);
  return { page, close: async () => { await page.unrouteAll({ behavior: 'ignoreErrors' }); await context.close(); } };
}

test('stopped work comes first, with its reason whole after one tap', async ({ browser }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  const setup = await browser.newContext({ viewport: DESK });
  try {
    await f.start();
    const mission = await goal(f, await setup.newPage());
    for (const viewport of [PHONE, DESK]) {
      const { page, close } = await patched(browser, f, viewport, state => { stop(state, rows(mission, 25)); });
      const card = page.locator(`main [data-goal="${mission}"]`), lines = card.locator('[data-turn]');
      await expect(lines).toHaveCount(viewport === PHONE ? 1 : 2);
      await expect(lines.first()).toContainText(/^Stopped.*restart limit reached/);
      await expect(lines.first()).toBeVisible();
      await expect(card.locator('[data-unknown]')).toHaveText('1 task in an unknown state');
      await expect(card.locator('[data-unknown]')).toBeVisible();
      await card.locator('button.counts').click();
      await expect(lines).toHaveCount(viewport === PHONE ? 25 : 27);
      await expect(card.locator('[data-count="stopped"]')).toHaveText('4stopped');
      await expect(card.locator('[data-turn="ws-row-2-task"][data-state="progress"]')).toContainText(/^UnknownTask 2 .*Overlord did not answer/);
      await expect(card.locator('[data-turn="ws-row-24-task"] .why')).toHaveText(`24 ${LONG} ${UNBROKEN}`);
      await expect(card.locator('[data-turn="ws-row-24-task"] .why + span')).toHaveText(NAME);
      expect(await card.locator('li > *').evaluateAll(all => all.filter(el => el.scrollWidth > el.clientWidth && getComputedStyle(el).display !== 'inline').map(el => el.textContent))).toEqual([]);
      expect(await page.locator('main.workspace').evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
      await close();
    }
  } finally { await setup.close(); await f.close(); }
});

test('a failing pickup says so and why without a tap, and the phone keeps the summary after it opens goals', async ({ browser }) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const setup = await browser.newContext({ viewport: DESK });
  try {
    await f.start();
    const mission = await goal(f, await setup.newPage());
    const seat = { enabled: true, skip: [], version: 1, reason: 'authenticate main: invalid seat key (at 2026-12-22 07:00:00 UTC)', failing: 'act' as const };
    const change = (state: Workspace) => { stop(state, rows(mission, 5), 3); state.seat = { ...state.seat, ...seat }; };
    for (const viewport of [PHONE, DESK]) {
      const { page, close } = await patched(browser, f, viewport, change);
      const summary = page.locator('main [data-workers] summary');
      await expect(summary).toHaveText(/^New work is not starting until someone acts\s*authenticate main: invalid seat key, last checked .*\d/);
      await expect(summary).toBeInViewport();
      const counts = page.locator('main [data-count]'), read = viewport === PHONE ? ['1stopped', '3in progress', '3ready', '3waiting'] : ['1', '0', '3', '3', '3'];
      await expect(counts.filter({ visible: true })).toHaveText(viewport === PHONE ? read : read.map(n => new RegExp(`^${n}`)));
      if (viewport === PHONE) {
        await page.getByRole('button', { name: 'Open goals and conversations', exact: true }).click();
        await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
        await expect(counts.filter({ visible: true })).toHaveText(read);
        await expect(summary).toContainText('New work is not starting');
        await expect(summary).toBeVisible();
        await expect(page.locator('main [data-turn][data-state="stopped"]').first()).toContainText('restart limit reached');
        await expect(page.locator('main [data-turn][data-state="stopped"]').first()).toBeVisible();
      }
      await close();
    }
  } finally { await setup.close(); await f.close(); }
});

const UNBROKEN = `https://example.test/${'artifact'.repeat(40)}`, NAME = `ar-${'0123456789abcdef'.repeat(4)}`;
const SLOT = 'Slot 1 failed its last preparation';

test('the start line keeps every recorded failure and is red only when someone must act', () => {
  const plain = 'No enabled worker CLI has both a usable quota and a matching login: 1 exhausted, 0 unknown (at 2026-12-22 07:00:00 UTC)', choice = `backoff until 2026-12-22 07:04:00 UTC · every task after: ${plain}`, key = 'key_mismatch: mint a key';
  const skip = 'Every worker CLI is skipped on this machine in Settings', full = 'slots_full (at 2026-12-22 07:00:00 UTC)';
  const next = `Next try ${clock('2026-12-22T07:04:00Z')}: `, tried = plain.replace(/ \(at .*\)/, `, last checked ${clock('2026-12-22T07:00:00Z')}`), strange = 'peer_held ws-one-task: ar-1 on elsewhere (at 2026-12-22 07:00:00 UTC)';
  const routed = 'ws-one-task: Task ws-one-task is routed to a live session; the seat loop will not start it';
  const table: [string | null, 'act' | 'retry' | 'task' | undefined, string | null, boolean?][] = [
    ['ready_blocked: 1 ready, none startable here (at 2026-12-22 07:00:00 UTC)', undefined, 'a question, a hold, its owner or its goal keeps each ready task from starting.'],
    [`${strange}. ${SLOT}`, undefined, SLOT],
    ['starting ws-one-task (at 2026-12-22 07:00:00 UTC)', undefined, null],
    [choice, 'retry', `${next}${tried}`],
    [`start_failed: ${routed}`, 'task', routed],
    [key, 'act', key, true],
    [`${skip} (at 2026-12-22 07:00:00 UTC)`, undefined, skip],
    [full, undefined, 'every worker slot is in use.'],
    ['no_work (at 2026-12-22 07:00:00 UTC)', undefined, null],
    [null, 'act', 'No reason was recorded.', true],
  ];
  for (const [reason, failing, said, act = false] of table) {
    const line = pickup({ enabled: true, skip: [], version: 1, reason, failing }, 1);
    expect(line && [`${line.why}${line.settings === undefined ? '' : ' Settings'}`, line.act], reason ?? '').toEqual(said && [said, act]);
    if (failing) expect(line!.said).toBe({ task: 'Some ready work did not start', retry: 'New work is not starting, it tries again on its own', act: 'New work is not starting until someone acts' }[failing]);
  }
  expect(pickup({ enabled: false, skip: [], version: 1, reason: SLOT }, 0)).toMatchObject({ act: false, settings: SLOT });
  expect(pickup({ enabled: true, skip: [], version: 1, reason: full }, 0)).toBeNull();
});

test('a waiting row on the board gives the reason it waits', async ({ browser }) => {
  const f = new Fixture();
  const setup = await browser.newContext({ viewport: DESK });
  try {
    await f.start();
    await goal(f, await setup.newPage());
    const { page, close } = await patched(browser, f, DESK, state => {
      state.waiting = [{ kind: 'work', thread: null, session: null, mission: 'ws-elsewhere', task: 'ws-waits-task', title: 'Waits for main', phase: 'waiting', standing: 'Waiting', since: null, why: 'main releases the slot' }];
    });
    await expect(page.getByRole('region', { name: 'Waiting', exact: true }).locator('[data-kind="work"]')).toContainText('main releases the slot');
    await close();
  } finally { await setup.close(); await f.close(); }
});

test('a phone that read one board shows the pickup state of that read on its home', () => {
  const seat = (failing: boolean) => ({ enabled: true, skip: [], version: 1, reason: 'needs AC_SEAT_KEY', failing });
  const empty = { actor: 'commander', boards: { list: [] }, questions: [], threads: [], goals: [], sessions: [], frames: [], comments: [], journal: { tasks: [], missions: [] }, wiki: { publications: [] } };
  const first = { ...empty, view: 'first', written: 0, seat: seat(false) } as unknown as First;
  expect(carry(first, { ...empty, scope: 'other', seat: seat(true) } as unknown as Workspace, '').seat?.failing).toBe(true);
});

test('each task gets one state, reason and holder from the records the server sent', () => {
  type Records = { phase: string; member?: boolean; undecided?: boolean; block?: string; turn?: string; wait?: string; why?: string };
  const long = 'w'.repeat(200), cut = `${long.slice(0, 180)}…`;
  const table: [Records, string, string][] = [
    [{ phase: 'ready', block: 'stopped' }, 'stopped Stopped', 'why'],
    [{ phase: 'reported', block: 'verify_failed', wait: 'judge' }, 'stopped Not verified Judge', 'why'],
    [{ phase: 'reported', block: 'queue_blocked', wait: 'judge' }, 'stopped Not landing Judge', 'why'],
    [{ phase: 'ready', undecided: true, wait: 'commander' }, 'undecided Undecided You', 'Asked under Decisions'],
    [{ phase: 'reported', undecided: true, turn: 'assess', wait: 'judge' }, 'undecided Undecided Judge (former main)', 'Waits for an answer'],
    [{ phase: 'waiting', block: 'waiting', why: long }, 'waiting Waiting', long],
    [{ phase: 'ready', block: 'on_hold' }, 'waiting On hold', 'why'],
    [{ phase: 'reported', block: 'queued', wait: 'judge' }, 'waiting In queue Judge', 'why'],
    [{ phase: 'reported', wait: 'judge' }, 'waiting Waiting Judge (former main)', 'said'],
    [{ phase: 'running', block: 'unknown' }, 'progress Unknown', 'why'],
    [{ phase: 'running' }, 'progress Taken main', ''],
    [{ phase: 'waiting', member: true, why: 'Prerequisites accepted' }, 'ready Ready Any member', 'Prerequisites accepted'],
    [{ phase: 'ready', block: 'paused' }, 'ready Ready', 'New work is not starting'],
    [{ phase: 'ready', block: 'unread' }, 'ready Ready', 'why'],
  ];
  const each = <T>(make: (r: Records, task: string) => T | null) => table.flatMap(([r], n) => make(r, `t${n}`) ?? []);
  const who = (r: Records) => ({ who: r.wait ?? null, main: false, former: r.wait === 'judge' && !r.block }), at = (task: string) => new Date(Number(task.slice(1)) * 1000).toISOString();
  const blocked = each((r, task) => r.block ? { ...who(r), mission: 'm', task, title: task, state: r.block, reason: r.why ? cut : 'why', since: at(task) } : null);
  const asks = `t${table.findIndex(([r]) => r.undecided && r.wait === 'commander')}`;
  const count = (...phases: string[]) => table.filter(([r]) => !r.undecided && !r.block && phases.includes(r.phase)).length;
  const home = { blocked, goals: [{ mission: 'm', met: 2, open: table.length, ready: count('ready', 'waiting') + 2, undecided: 2, working: 2, reported: 3, waiting: 1, held: 1, queued: 1 }] };
  const shared = { home, sessions: [{ id: 'judge', label: 'Judge' }, { id: 'worker', label: 'Worker' }], goals: [],
    threads: each((_, task) => ({ id: task, target: { kind: 'task', id: task }, session: 'worker' })), actor: 'commander', questions: [], decisions: [{ question: 'q', thread: 'side', goal: 'm', repository: null }], journal: { tasks: [], missions: [] } } as unknown as Workspace;
  shared.threads.unshift({ id: 'side', target: { kind: 'task', id: 't3' }, session: 'judge' } as unknown as Workspace['threads'][number]);
  const card = { mission: 'm', repository: 'ac', met: 2, work: each((r, task) => ({ task, title: task, repository: 'ac', phase: r.phase, undecided: !!r.undecided, asked: task === asks ? { who: 'commander', thread: 'side', question: 'q' } : undefined, standing: 'said', why: r.why, since: at(task), resumes_by: r.member ? { kind: 'member' } : undefined, holder: r.wait ? who(r) : r.phase === 'running' ? { who: 'worker', main: true, former: false } : undefined })) } as unknown as Workspace['goals'][number];
  const rows = rowsOf(shared, card);
  for (const [n, [, state, reason]] of table.entries()) { const row = rows.find(r => r.task === `t${n}`)!; expect([`${row.state} ${row.word} ${row.who}`.trim(), row.reason]).toEqual([state, reason]); }
  expect(rows.map(r => r.task)).toEqual(table.map((_, n) => `t${n}`));
  expect(rows.map(r => r.thread)).toEqual(rows.map(r => r.task === asks ? 'side' : r.task));
  const said = (change: Partial<Workspace>, repo?: string) => rowsOf({ ...shared, ...change } as Workspace, card, repo).find(r => r.task === asks)!.reason;
  expect([said({}, 'ac'), said({ decisions: [] }), said({ actor: 'worker' })]).toEqual(['Waits for your answer', 'Waits for your answer', 'Waits for an answer']);
  expect(rows[8]).toMatchObject({ holder: 'judge', former: true });
  const counts = { accepted: 2, left: 14, stopped: 3, undecided: 2, waiting: 4, progress: 2, ready: 3 }, first = { mission: 'm', repository: 'ac' } as unknown as Workspace['goals'][number];
  expect(tallyOf(shared, card)).toEqual(counts);
  expect(tallyOf(shared, first)).toEqual(counts);
  const old = structuredClone(shared), before = old.home!.goals[0]!;
  delete before.undecided; before.ready = 14;
  expect(tallyOf(old, first)).toEqual({ ...counts, undecided: 0, progress: 0, ready: 7 });
});

test('the longest stopped come first by when each stop began, and any other time says what it is', async ({ browser }) => {
  const f = new Fixture();
  const setup = await browser.newContext({ viewport: DESK });
  try {
    await f.start();
    const mission = await goal(f, await setup.newPage());
    const ago = (minutes: number) => new Date(Date.now() - minutes * 60_000 - 5000).toISOString();
    const made: Partial<HomeBlock>[] = [
      { state: 'stopped', since: ago(4320), dated_by: 'sortie' },
      { state: 'stopped', since: ago(1500), dated_by: 'sortie', stopped: ago(2) },
      { state: 'stopped', since: ago(300), dated_by: 'sortie', stopped: ago(180) },
      { state: 'on_hold', since: ago(4320), dated_by: 'reopened', stopped: ago(4) },
      { state: 'queued', since: ago(60), dated_by: 'report' },
      { state: 'waiting', since: ago(30), dated_by: 'report' },
    ];
    {
      const { page, close } = await patched(browser, f, DESK, state => {
        stop(state, rows(mission, made.length).map((row, n) => ({ ...row, ...made[n] })));
        state.goals.find(g => g.mission === mission)!.pulse!.turns = [];
      });
      const lines = page.locator(`main [data-goal="${mission}"] [data-turn]`), read = async (count: number) => (await lines.evaluateAll(all => all.map(el => `${el.getAttribute('data-turn')!.slice(7, 8)} ${el.querySelector('.since')!.textContent}`))).slice(0, count);
      await expect(lines).toHaveCount(2);
      expect(await read(2)).toEqual(['2 3h 0m', '1 2m']);
      await page.locator(`main [data-goal="${mission}"] button.counts`).click();
      expect(await read(6)).toEqual(['2 3h 0m', '1 2m', '0 taken 3d 0h', '4 1h 0m', '5 30m', '3 4m']);
      await close();
    }
  } finally { await setup.close(); await f.close(); }
});
