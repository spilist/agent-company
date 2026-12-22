import { test, expect, type Browser, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { carry } from '../src/boardScope.ts';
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
    mission, goal_title: 'Goal', task: `ws-row-${n}-task`, title: `Task ${n} with a title that is too long for one line on a phone`, thread: null,
    state: n >= 4 && n < 8 ? 'stopped' : n === 9 ? 'unknown' : 'waiting',
    reason: n >= 4 && n < 8 ? `restart limit reached · ws-row-${n}-task` : n === 9 ? 'Overlord did not answer' : `${n} ${LONG}`,
    who: null, main: false, former: false, since: '2026-12-20T00:00:00Z',
  }));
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

const top = (page: Page, selector: string) => page.locator(`main.workspace ${selector}`).first().evaluate(el => Math.round(el.getBoundingClientRect().top + el.closest('main')!.scrollTop));

test('stopped work takes the same few lines however much there is, on the phone home and the desktop board', async ({ browser }) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const setup = await browser.newContext({ viewport: DESK });
  try {
    await f.start();
    const mission = await goal(f, await setup.newPage());
    for (const viewport of [PHONE, DESK]) {
      const tops: number[] = [];
      for (const count of [0, 3, 25]) {
        const { page, close } = await patched(browser, f, viewport, state => { if (state.home) state.home.blocked = rows(mission, count); });
        const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
        await expect(goals).toBeVisible();
        const blocked = page.getByRole('region', { name: 'Blocked and waiting', exact: true });
        await expect(blocked).toHaveCount(count ? 1 : 0);
        tops.push(await top(page, '[data-destination="goals"]'));
        if (count === 25) {
          const lines = blocked.locator('.blocked-row');
          await expect(lines).toHaveCount(3);
          await expect(lines.nth(0)).toContainText('4 tasks');
          await expect(lines.nth(0)).toContainText('restart limit reached');
          await expect(lines.nth(1)).toContainText('Unknown');
          await expect(lines.nth(2)).toContainText('0 main repairs');
          for (const line of await lines.all()) expect((await line.boundingBox())!.height).toBeLessThan(30);
          const why = await lines.nth(2).locator('.why').evaluate(el => ({ cut: el.scrollWidth > el.clientWidth, mark: getComputedStyle(el).textOverflow, width: el.clientWidth }));
          expect(why).toMatchObject({ cut: true, mark: 'ellipsis' });
          expect(why.width).toBeGreaterThan(100);
          await blocked.getByRole('button', { name: 'Show all 25', exact: true }).click();
          await expect(blocked.locator('[data-blocked]')).toHaveCount(25);
          const last = blocked.locator('[data-blocked="ws-row-24-task"] .why');
          await expect(last).toContainText(LONG);
          expect(await last.evaluate(el => el.scrollWidth <= el.clientWidth || getComputedStyle(el).overflow === 'visible')).toBe(true);
          expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(viewport.width);
          await blocked.getByRole('button', { name: 'Show less', exact: true }).click();
          if (viewport === DESK) {
            await expect(page.locator(`main [data-goal="${mission}"]`)).toBeInViewport({ ratio: 1 });
            expect(await top(page, '[aria-label="Decisions waiting for you"]')).toBeLessThan(await top(page, '[data-work-summary]'));
          }
        }
        await close();
      }
      expect(tops[2], `${viewport.width}: ${tops}`).toBe(tops[1]);
      expect(tops[2]! - tops[0]!, `${viewport.width}: ${tops}`).toBeLessThanOrEqual(viewport.height * 0.3);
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
    let seat = { enabled: true, skip: [], version: 1, reason: 'authenticate main: invalid seat key (at 2026-12-22 07:00:00 UTC)', failing: true };
    const change = (state: Workspace) => { if (state.home) { state.home.blocked = rows(mission, 5); state.home.goals[0]!.ready = 3; } state.seat = { ...state.seat, ...seat }; };
    for (const viewport of [PHONE, DESK]) {
      const { page, close } = await patched(browser, f, viewport, change);
      const summary = page.locator('main [data-workers] summary');
      await expect(summary).toHaveText('Automatic pickup is failing: authenticate main: invalid seat key · 3 ready tasks wait');
      await expect(summary).toBeInViewport();
      if (viewport === PHONE) {
        await page.getByRole('button', { name: 'Open goals and conversations', exact: true }).click();
        await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
        await expect(summary).toContainText('Automatic pickup is failing');
        await expect(page.locator('main [data-blocked]').first()).toBeVisible();
      }
      await close();
    }
    seat = { ...seat, reason: 'landing (at 2026-12-22 07:00:00 UTC)', failing: false };
    const { page, close } = await patched(browser, f, PHONE, change);
    await expect(page.locator('main [data-workers] summary')).toHaveText('Automatic pickup on · new work waits for finished reports to land · 3 ready tasks wait');
    await close();
  } finally { await setup.close(); await f.close(); }
});

test('a waiting row on the board gives the reason it waits', async ({ browser }) => {
  const f = new Fixture();
  const setup = await browser.newContext({ viewport: DESK });
  try {
    await f.start();
    const mission = await goal(f, await setup.newPage());
    const { page, close } = await patched(browser, f, DESK, state => {
      state.waiting = [{ kind: 'work', thread: null, session: null, mission, task: 'ws-waits-task', title: 'Waits for main', phase: 'waiting', standing: 'Waiting', since: null, why: 'main releases the slot', pulsed: false }];
    });
    await expect(page.getByRole('region', { name: 'Waiting', exact: true }).locator('[data-kind="work"]')).toContainText('main releases the slot');
    await close();
  } finally { await setup.close(); await f.close(); }
});

test('the performance panel withdraws its verdict when a reading fails or grows old', async ({ page }) => {
  const f = new Fixture();
  let answers = true;
  await page.route('**/api/response-performance', route => answers ? route.fulfill({ json: { level: 'ok', stale: false } }) : route.fulfill({ status: 500, body: 'no' }));
  try {
    await f.start();
    await page.clock.install();
    await f.connect(page);
    const summary = page.locator('.performance summary');
    await expect(summary).toHaveText('Board performance · Within budget');
    answers = false;
    await page.clock.fastForward(30000);
    await expect(summary).toHaveText('Board performance · Not confirmed · the last reading failed, before that within budget');
    answers = true;
    await page.clock.fastForward(30000);
    await expect(summary).toHaveText('Board performance · Within budget');
    await page.evaluate(() => Object.defineProperty(document, 'hidden', { configurable: true, get: () => true }));
    for (let n = 0; n < 4; n++) await page.clock.fastForward(30000);
    await expect(summary).toHaveText('Board performance · Not confirmed · the last reading is old, before that within budget');
  } finally { await f.close(); }
});

test('a phone that read one board shows the pickup state of that read on its home', () => {
  const seat = (failing: boolean) => ({ enabled: true, skip: [], version: 1, reason: 'needs AC_SEAT_KEY', failing });
  const empty = { actor: 'commander', boards: { list: [] }, questions: [], threads: [], goals: [], sessions: [], frames: [], comments: [], journal: { tasks: [], missions: [] }, wiki: { publications: [] } };
  const first = { ...empty, view: 'first', written: 0, seat: seat(false) } as unknown as First;
  expect(carry(first, { ...empty, scope: 'other', seat: seat(true) } as unknown as Workspace, '').seat?.failing).toBe(true);
});
