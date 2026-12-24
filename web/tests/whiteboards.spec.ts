import { rename } from 'node:fs/promises';
import { join } from 'node:path';
import { test, expect, type Browser, type Page, type Route } from '@playwright/test';
import { Fixture, workspaceTest } from './workspace-fixture.ts';
import { workspaceAccessKey } from '../src/workspace.ts';

const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64');

/** A goal with two tasks, the second with numbered conditions, and a conversation about each, beside one about nothing. */
async function company(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll();
  const source = (await f.state()).comments[0].source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object;
  const work = async (title: string, requirements: string) => f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goal, mission_revision: 1, title, requirements, consumer: 'fixture-claude', session: null });
  const first = (await work('Observe the journey', `1. The failed caller is kept.\n2. The cause is named.${' Every detail a reader needs is written down.'.repeat(40)} The last words.`)).result.object;
  const second = (await work('Repair the cause on a clean machine', 'The repair is verified.')).result.object;
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  await page.goto(`${f.origin}/agent-company/`);
  return { thread, goal, first, second };
}

test('boards retain their layout, conditions and conversations through zoom and browser history', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await page.addInitScript(() => {
      const measured = Object.assign(window, { layoutShift: 0 });
      new PerformanceObserver(list => {
        for (const entry of list.getEntries() as (PerformanceEntry & { value: number; hadRecentInput: boolean })[]) {
          if (!entry.hadRecentInput) measured.layoutShift += entry.value;
        }
      }).observe({ type: 'layout-shift', buffered: true });
    });
    await f.start();
    const { goal, first, second } = await company(f, page);
    // The company draws each repository and the board of everything else; a goal is drawn inside its repository.
    await expect(page.locator('[data-repository]')).toHaveCount(1);
    await expect(page.locator('[data-board="other"] [data-thread]')).toHaveCount(1);
    await expect(page.locator('[data-board="other"]')).toContainText('Make first use work without my help.');
    await page.getByRole('region', { name: 'ac repository', exact: true }).getByRole('link', { name: 'ac', exact: true }).click();
    await expect(page).toHaveURL(`${f.origin}/agent-company/ac`);
    const plot = page.locator(`[data-board="mission:${goal}"]`);
    await expect(plot.getByRole('link', { name: 'First use works', exact: true })).toBeVisible();
    await expect(plot.locator('[data-thread]')).toHaveCount(2);
    await expect(plot).toContainText('Observe the journey');
    await expect(plot).toContainText('Repair the cause');
    await expect(plot.locator('[data-square="unmet"]')).toHaveCount(3);
    await expect(plot.locator('[data-square="unmet"]').first()).toHaveText('□');
    await expect(plot.locator('.conditions li')).toHaveCount(3);
    for (const area of ['화이트보드', '중대']) await expect(page.locator('[data-kind="area"]', { hasText: area })).toHaveCount(1);
    const columns = () => page.locator('.plot').evaluateAll(all => new Set(all.map(el => Math.round(el.getBoundingClientRect().left))).size);
    await page.setViewportSize({ width: 1280, height: 800 });
    expect(await page.locator('.plot').first().evaluate(el => el.getBoundingClientRect().width)).toBeGreaterThanOrEqual(480);
    await page.setViewportSize({ width: 1920, height: 1080 });
    expect(await columns()).toBeGreaterThanOrEqual(3);
    await page.setViewportSize({ width: 390, height: 844 });
    expect(await columns()).toBe(1);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    for (const title of await page.locator('.plot h2 a').all()) expect(await title.evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
    await page.setViewportSize({ width: 1280, height: 800 });
    await plot.getByRole('link', { name: 'First use works', exact: true }).click();
    const drawn = page.getByRole('region', { name: 'First use works whiteboard', exact: true });
    for (const task of [first, second]) await expect(drawn.locator(`[data-thread="${(await f.state()).threads.find(t => t.target.kind === 'task' && t.target.id === task)!.id}"]`)).toHaveCount(1);
    const clipping = await drawn.locator('.note').evaluateAll(notes => notes.map(note => {
      const content = note.querySelector('.note-content')!.getBoundingClientRect();
      const footer = note.querySelector('.note-foot')!.getBoundingClientRect();
      return Math.max(0, footer.bottom - content.bottom, footer.bottom - note.getBoundingClientRect().bottom);
    }));
    expect(clipping).toEqual([0, 0]);
    const onBoard = await drawn.locator('[data-thread]').evaluateAll(all => all.map(el => el.getAttribute('data-thread')));
    expect(new Set(onBoard).size, 'a conversation is on the board only once').toBe(onBoard.length);
    const root = `${f.origin}/agent-company/`;
    await expect(page).toHaveURL(`${root}ac/mission:${goal}`);
    await expect(page.getByRole('heading', { level: 1, name: 'First use works' })).toBeVisible();
    await expect(page.locator('.zoom .conditions li')).toHaveCount(3);
    await expect(page.locator('.zoom .conditions li').nth(1)).toContainText('The cause is named.');
    await expect(page.locator('.doing').first()).toContainText('Observe the journey');
    await expect(page.getByRole('button', { name: /^Open conversation:/ }).first()).toBeVisible();
    const thread = (await f.state()).threads.find(t => t.target.kind === 'task' && t.target.id === first)!.id;
    // On a phone the goal page shows one line of each condition. The task's conversation shows the whole of it.
    await page.setViewportSize({ width: 390, height: 844 });
    await page.locator(`article[data-thread="${thread}"] .note-content`).click();
    await expect(page).toHaveURL(`${root}ac/mission:${goal}/${thread}`);
    const asked = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const summary = asked.getByText('What was asked', { exact: true });
    await summary.click();
    const whole = asked.locator('.reports li').last();
    await expect(whole).toContainText('The last words.');
    await expect(whole).toBeVisible();
    await expect(summary, 'what was opened stays where the reader is').toBeInViewport();
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goBack();
    await expect(page).toHaveURL(`${root}ac/mission:${goal}`);
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeHidden();
    await page.goBack();
    await expect(page).toHaveURL(`${root}ac`);
    await expect(page.locator('[data-board]').first()).toBeVisible();
    await page.goForward();
    await expect(page).toHaveURL(`${root}ac/mission:${goal}`);
    await page.goForward();
    await expect(page).toHaveURL(`${root}ac/mission:${goal}/${thread}`);
    await page.reload();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await page.getByRole('link', { name: 'ac', exact: true }).click();
    await expect(page).toHaveURL(`${root}ac`);
    await page.getByRole('link', { name: 'Company', exact: true }).click();
    await expect(page).toHaveURL(root);
    await page.getByRole('region', { name: 'ac repository', exact: true }).getByRole('link', { name: 'ac', exact: true }).click();
    await page.locator(`[data-board="mission:${goal}"]`).getByRole('link', { name: 'First use works', exact: true }).click();
    await expect(page).toHaveURL(`${root}ac/mission:${goal}`);
    await page.locator(`article[data-thread="${thread}"] .note-content`).click();
    const input = page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('textbox', { name: 'Message', exact: true });
    await input.fill('Keep this draft in place.');
    const place = async () => (await input.boundingBox())!;
    const originalPosition = await place();
    const polls = () => page.evaluate(() => performance.getEntriesByType('resource').filter(e => e.name.endsWith('/api/state')).length);
    const shifts = () => page.evaluate(() => (window as unknown as { layoutShift: number }).layoutShift);
    await page.evaluate(() => { (window as unknown as { layoutShift: number }).layoutShift = 0; });
    const seen = await polls();
    await expect.poll(polls, { timeout: 20000 }).toBeGreaterThanOrEqual(seen + 1);
    expect(await shifts(), 'cumulative layout shift while only the time passes').toBe(0);
    expect(await place(), 'the input has not moved').toEqual(originalPosition);
    await f.apply('commander', { operation: 'comment', thread, body: 'Another message arrives while the commander writes.' });
    const seenAgain = await polls();
    await expect.poll(polls, { timeout: 20000 }).toBeGreaterThanOrEqual(seenAgain + 1);
    await expect(page.getByText('Another message arrives while the commander writes.').first()).toBeVisible();
    expect(await place(), 'the input has not moved when new records arrive').toEqual(originalPosition);
    expect(await input.inputValue()).toBe('Keep this draft in place.');
  } finally { await f.close(); }
});

test('a decision is answered with a pasted image from its conversation in one go', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Which of these looks right?'); await f.enroll();
    const image = await page.request.post(`${f.origin}/agent-company/api/images`, { data: png, headers: { Authorization: `Bearer ${f.token}` } });
    const { id } = await image.json();
    const screenshot = await page.screenshot({ clip: { x: 0, y: 0, width: 8, height: 8 } });
    const old = await page.request.post(`${f.origin}/agent-company/api/images`, { data: screenshot, headers: { Authorization: `Bearer ${f.token}` } });
    const { id: prior } = await old.json();
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Same screen twice', images: [prior, prior] });
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Additional context.\n'.repeat(120) });
    const asked = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Does this screen look right?', images: [id, id], options: [], respondent: 'commander', affects: [], supersedes: null });
    await page.goto(`${f.origin}/agent-company/`);
    const card = page.locator(`[data-decision="${asked.key}"]`);
    await expect(card).toBeVisible();
    let downloads = 0;
    page.on('request', request => { if (request.url().endsWith('/images/' + prior)) downloads++; });
    await card.getByRole('link', { name: 'Read grounds', exact: true }).click();
    await expect(page.getByAltText('Decision grounds. Tap to enlarge.')).toHaveCount(2);
    expect(downloads).toBe(0);
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const file = { name: 'screen.png', mimeType: 'image/png', buffer: png };
    await pane.getByLabel('Attach images to the answer').setInputFiles([file, file]);
    const remove = pane.getByRole('button', { name: 'Remove attached image' });
    await expect(remove).toHaveCount(2);
    await remove.first().click();
    await expect(remove).toHaveCount(1);
    await pane.getByRole('textbox', { name: 'Your answer', exact: true }).fill('This one.');
    await pane.getByRole('button', { name: 'Send answer ↗', exact: true }).click();
    await expect(card).toHaveCount(0);
    const answer = (await f.state()).comments.at(-1)!;
    expect([answer.actor, answer.body, answer.images.length]).toEqual(['commander', 'This one.', 1]);
    const attached = pane.getByAltText('Attached to this message');
    await pane.getByText('This one.', { exact: true }).last().scrollIntoViewIfNeeded();
    await expect(attached.last()).toBeVisible();
    await pane.getByText('Same screen twice').evaluate(node => node.scrollIntoView({ block: 'center' }));
    await expect(attached).toHaveCount(3);
    expect(downloads).toBe(1);
  } finally { await f.close(); }
});

test('opening the page through a recognised tailnet identity never draws the access-key form first', async ({ browser }) => {
  test.skip(process.platform !== 'linux', 'Proxy owner evidence is available only on Linux.');
  const f = new Fixture(); f.commanderLogin = 'commander@fixture.test';
  try {
    await f.start();
    const context = await browser.newContext({ extraHTTPHeaders: { 'Tailscale-User-Login': 'commander@fixture.test', 'X-Forwarded-For': '100.64.0.1' } });
    const page = await context.newPage();
    await page.route('**/api/identity', async route => { await new Promise(done => setTimeout(done, 1500)); await route.continue(); });
    const drawn: boolean[] = [];
    await page.exposeFunction('formDrawn', (seen: boolean) => drawn.push(seen));
    await page.addInitScript(() => { new MutationObserver(() => (window as unknown as { formDrawn: (seen: boolean) => void }).formDrawn(!!document.querySelector('.welcome'))).observe(document, { childList: true, subtree: true }); });
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('.plots [data-board]').first()).toBeVisible({ timeout: 15000 });
    expect(drawn.some(Boolean), 'the key form was drawn while the identity was being read').toBe(false);
    const keyless = await browser.newContext(); const other = await keyless.newPage();
    await other.goto(`${f.origin}/agent-company/`);
    await expect(other.getByLabel('Access key', { exact: true })).toBeVisible();
  } finally { await f.close(); }
});

test('area cards count placed goals and zoom keeps closed goals behind their own disclosure', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const home = f.origin + '/agent-company/ac', form = page.getByRole('form', { name: 'New request composer', exact: true });
    const place = async (title: string, closed: boolean) => {
      const task = (await f.apply('commander', { operation: 'open', title, body: title, requirements: 'Inspect the board.', consumer: 'commander', session: null })).result.object;
      const mission = (await f.state()).goals.find(g => g.work.some(w => w.task === task))!.mission;
      await f.apply('commander', { operation: 'place_goal', mission, area: 'board', previous: null, reason: 'This goal concerns the board.' });
      if (closed) {
        await f.apply('commander', { operation: 'cancel', task, expected: (await f.thread(task)).basis.task!.expected, reason: 'Retired design.' });
        const goal = (await f.state()).goals.find(g => g.mission === mission)!;
        await f.apply('commander', { operation: 'conclude_goal', mission, mission_revision: 1, work_key: goal.work_key!, outcome: 'stopped', reason: 'Retired design.', evidence: [{ reference: 'fixture', observation: 'Withdrawn.' }] });
      }
      return mission;
    };
    const closed = await place('Earlier layout', true);
    const open = await place('Readable board on a phone', false);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(home);
    const card = page.locator('[data-board="area:ac:board"]');
    await expect(card).toContainText('1 open · 1 closed');
    await expect(page.locator('[data-board="area:ac:conversation"]')).toContainText('0 goals'); await card.screenshot({ path: info.outputPath('area-card.png') });
    await card.getByRole('link', { name: '화이트보드' }).click();
    const area = page.locator('[data-zoom="area:ac:board"]');
    const active = area.getByRole('link', { name: 'Readable board on a phone' });
    const archived = area.getByRole('link', { name: 'Earlier layout' });
    await expect(active).toBeVisible();
    await expect(archived).toBeHidden(); await area.screenshot({ path: info.outputPath('area.png') });
    await area.getByText('Closed goals (1)').click();
    await expect(area.locator('li a')).toHaveText(['Readable board on a phone', 'Earlier layout']);
    await expect(area.locator('li .outcome')).toHaveText('Stopped'); await area.screenshot({ path: info.outputPath('area-expanded.png') });
    await archived.click();
    await expect(page.locator(`[data-zoom="mission:${closed}"]`)).toBeVisible();
    await expect(page.locator(`[data-zoom="mission:${closed}"] [data-goal-outcome]`)).toHaveText('Stopped');
    await page.goBack();
    await active.click();
    await expect(page.locator(`[data-zoom="mission:${open}"]`)).toBeVisible();
    await page.goBack(); await expect(area).toBeVisible();
    await form.getByPlaceholder('Request…', { exact: true }).fill('Asked from an area');
    await form.getByRole('button', { name: 'Send', exact: true }).click();
    await expect.poll(async () => { const now = await f.state(); return now.threads.find(t => t.id === now.comments.find(c => c.body === 'Asked from an area')?.thread)?.target; }).toEqual({ kind: 'main' });
  } finally { await f.close(); }
});

test.describe('access key form', () => {
  type Answer = (route: Route) => Promise<unknown>;
  const neverAnswers: Answer = () => new Promise(() => {});
  const refusedConnection: Answer = route => route.abort('connectionrefused');
  const badGateway: Answer = route => route.fulfill({ status: 502, body: 'Bad Gateway' });

  async function watchFormEverDrawn(page: Page) {
    await page.addInitScript(() => { new MutationObserver(() => { if (document.querySelector('.welcome')) document.documentElement.dataset.asked = 'yes'; }).observe(document, { childList: true, subtree: true }); });
    return () => page.locator('html').getAttribute('data-asked');
  }

  async function answers(page: Page, path: string, sequence: Answer[]) {
    const asked = { count: 0 };
    await page.route(path, route => sequence[Math.min(asked.count++, sequence.length - 1)]!(route));
    return asked;
  }

  const connecting = (page: Page) => page.getByText(/Connecting to the workspace… retrying/);
  const board = (page: Page) => page.getByRole('textbox', { name: 'New request', exact: true });
  const key = (page: Page) => page.getByLabel('Access key', { exact: true });

  for (const size of [{ width: 390, height: 844 }, { width: 1280, height: 800 }]) {
    test(`${size.width}px: an identity read that times out, is refused a connection or gets 502 is asked again without ever drawing the key form`, async ({ page }, info) => {
      test.slow();
      const f = new Fixture();
      try {
        await f.start();
        await page.setViewportSize(size);
        const form = await watchFormEverDrawn(page);
        const offered: Answer = route => route.fulfill({ json: { credential: f.token } });
        const asked = await answers(page, '**/api/identity', [neverAnswers, refusedConnection, badGateway, offered]);
        await page.goto(`${f.origin}/agent-company/`);
        await expect(connecting(page)).toBeVisible({ timeout: 15000 });
        await page.screenshot({ path: info.outputPath(`connecting-${size.width}.png`) });
        await expect(page.locator('main.workspace')).toBeVisible({ timeout: 20000 });
        expect(asked.count).toBe(4);
        expect(await form()).toBeNull();
        await expect(connecting(page)).toHaveCount(0);
      } finally { await page.unrouteAll({ behavior: 'ignoreErrors' }); await f.close(); }
    });
  }

  test('an identity answer slower than five seconds still signs in on the first ask', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      const form = await watchFormEverDrawn(page);
      const asked = await answers(page, '**/api/identity', [async route => { await new Promise(done => setTimeout(done, 7000)); await route.fulfill({ json: { credential: f.token } }); }]);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(page.locator('main.workspace')).toBeVisible({ timeout: 20000 });
      expect(asked.count).toBe(1);
      expect(await form()).toBeNull();
    } finally { await f.closeRouted(page); }
  });

  test('a stored key survives a server that cannot read its own key file, and opens the page once it can', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      const file = join(f.store, 'commander.key');
      const form = await watchFormEverDrawn(page);
      await page.addInitScript(([name, value]) => { if (!sessionStorage.getItem('seeded')) { sessionStorage.setItem('seeded', 'yes'); sessionStorage.setItem(name!, value!); } }, [workspaceAccessKey, f.token]);
      await rename(file, `${file}.away`);
      await page.route('**/api/identity', route => route.abort('connectionrefused'));
      await page.goto(`${f.origin}/agent-company/`);
      await expect(page.getByText('Workspace unavailable (503).')).toHaveCount(1, { timeout: 25000 });
      expect(await page.evaluate(name => sessionStorage.getItem(name), workspaceAccessKey)).toBe(f.token);
      await rename(`${file}.away`, file);
      await expect(page.locator('main.workspace')).toBeVisible({ timeout: 20000 });
      expect(await form()).toBeNull();
    } finally { await f.closeRouted(page); }
  });

  test('a stored key whose first board reads time out, are refused a connection or get 502 keeps connecting and opens without the key form', async ({ page }) => {
    const f = new Fixture();
    test.slow();
      try {
      await f.start();
      await page.setViewportSize({ width: 390, height: 844 });
      const form = await watchFormEverDrawn(page);
      await page.addInitScript(([name, value]) => sessionStorage.setItem(name!, value!), [workspaceAccessKey, f.token]);
      await answers(page, '**/api/state', [neverAnswers, refusedConnection, badGateway, route => route.continue()]);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(connecting(page)).toBeVisible({ timeout: 15000 });
      await expect(page.getByText('Workspace unavailable (502).')).toHaveCount(1);
      await expect(page.locator('main.workspace')).toBeVisible({ timeout: 20000 });
      expect(await form()).toBeNull();
    } finally { await page.unrouteAll({ behavior: 'ignoreErrors' }); await f.close(); }
  });

  test('a stored key the server rejects is replaced by the identity once it answers, without the key form', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      const form = await watchFormEverDrawn(page);
      await page.addInitScript(([name, value]) => { if (!sessionStorage.getItem(name!)) sessionStorage.setItem(name!, value!); }, [workspaceAccessKey, '0'.repeat(64)]);
      const asked = await answers(page, '**/api/identity', [badGateway, refusedConnection, route => route.fulfill({ json: { credential: f.token } })]);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(connecting(page)).toBeVisible();
      await expect(page.getByText('The access key was not accepted.')).toHaveCount(0);
      await expect(page.locator('main.workspace')).toBeVisible({ timeout: 20000 });
      expect(asked.count).toBe(3);
      expect(await form()).toBeNull();
    } finally { await f.closeRouted(page); }
  });

  test('a key rejected while the board is shown can be re-asked with Reconnect', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await page.clock.install();
      const form = await watchFormEverDrawn(page);
      const offered: Answer = route => route.fulfill({ json: { credential: f.token } });
      const asked = await answers(page, '**/api/identity', [offered, badGateway, offered]);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(board(page)).toBeVisible();
      await rejectOnce(page);
      await page.clock.runFor(3000);
      const notice = page.locator('[data-notice="workspace-disconnected"], [data-notice="workspace-error"]');
      await expect.poll(() => asked.count).toBe(2);
      await page.clock.pauseAt(await page.evaluate(() => Date.now()) + 1000);
      await expect(notice).toContainText('The workspace has not answered yet.');
      await notice.getByRole('button', { name: 'Reconnect', exact: true }).click();
      await expect(notice).toHaveCount(0);
      expect(asked.count).toBe(3);
      expect(await form()).toBeNull();
    } finally { await f.closeRouted(page); }
  });

  for (const status of [404, 403]) {
    test(`an identity answered ${status} asks for a key and is not asked again`, async ({ page }) => {
      const f = new Fixture();
      try {
        await f.start();
        await page.clock.install();
        const asked = await answers(page, '**/api/identity', [route => route.fulfill({ status, json: { error: 'No.' } })]);
        await page.goto(`${f.origin}/agent-company/`);
        await expect(key(page)).toBeVisible();
        await page.clock.runFor(10000);
        await expect(key(page)).toBeVisible();
        expect(asked.count).toBe(1);
      } finally { await f.closeRouted(page); }
    });
  }

  test('Disconnect stays disconnected although the identity would sign in', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await page.clock.install();
      const asked = await answers(page, '**/api/identity', [route => route.fulfill({ json: { credential: f.token } })]);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(board(page)).toBeVisible();
      await page.getByRole('button', { name: 'Settings', exact: true }).click();
      await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
      await expect(key(page)).toBeVisible();
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await page.clock.runFor(10000);
      await expect(key(page)).toBeVisible();
      expect(asked.count).toBe(1);
    } finally { await f.closeRouted(page); }
  });

  test('an identity reply that arrives after Disconnect does not sign back in', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await page.clock.install();
      const offered: Answer = route => route.fulfill({ json: { credential: f.token } });
      const held = Promise.withResolvers<void>();
      const asked = await answers(page, '**/api/identity', [offered, async route => { await held.promise; await offered(route); }]);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(board(page)).toBeVisible();
      await rejectOnce(page);
      await page.clock.runFor(3000);
      await expect.poll(() => asked.count).toBe(2);
      await page.getByRole('button', { name: 'Settings', exact: true }).click();
      await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
      const replied = page.waitForResponse('**/api/identity');
      held.resolve();
      await (await replied).finished();
      await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
      await page.clock.runFor(10000);
      expect(await page.evaluate(name => sessionStorage.getItem(name), workspaceAccessKey)).toBeNull();
      await expect(key(page)).toBeVisible();
    } finally { await f.closeRouted(page); }
  });

  test('an offered credential the board keeps rejecting is asked again only on a wake', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await page.clock.install();
      const form = await watchFormEverDrawn(page);
      const asked = await answers(page, '**/api/identity', [route => route.fulfill({ json: { credential: f.token } })]);
      await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }));
      await page.goto(`${f.origin}/agent-company/`);
      await expect.poll(() => asked.count).toBe(1);
      await page.waitForTimeout(1000);
      expect(asked.count).toBe(1);
      await page.clock.runFor(3000);
      await expect.poll(() => asked.count).toBe(2);
      expect(await form()).toBeNull();
    } finally { await f.closeRouted(page); }
  });

  test('a key form over a board once shown offers no Reconnect that cannot act', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await page.clock.install();
      await answers(page, '**/api/identity', [route => route.fulfill({ json: { credential: f.token } }), route => route.fulfill({ status: 404 })]);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(board(page)).toBeVisible();
      await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }));
      await page.clock.runFor(3000);
      await expect(key(page)).toBeVisible();
      await expect(page.locator('[data-notice="workspace-disconnected"]')).toBeVisible();
      await expect(page.getByRole('button', { name: 'Reconnect', exact: true })).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });

  for (const size of [{ width: 390, height: 844 }, { width: 1280, height: 800 }]) {
    test(`${size.width}px: a settings save that gets no answer says so on the settings screen and can be retried`, async ({ page }, info) => {
      const f = new Fixture();
      try {
        await f.start();
        await page.setViewportSize(size);
        await f.connect(page);
        await page.getByRole('button', { name: 'Settings', exact: true }).click();
        await page.route('**/api/commands', badGateway);
        await page.route('**/api/state', badGateway);
        const save = page.getByRole('switch', { name: 'Automatic starts', exact: true });
        await save.click();
        const notice = page.locator('.company-settings [data-notice="workspace-pending"]');
        await expect(notice).toContainText('This change is not confirmed saved.');
        await save.scrollIntoViewIfNeeded();
        await expect(notice).toBeInViewport();
        await expect(save).toBeDisabled();
        await expect(save).toHaveAttribute('aria-checked', 'false');
        const said = page.locator('.company-settings [data-notice="setting-not-saved"]');
        await expect(said).toHaveText('No answer came, so this may not be saved. Retry above.');
        await page.screenshot({ path: info.outputPath(`unconfirmed-save-${size.width}.png`) });
        expect((await f.state()).seat?.enabled ?? false).toBe(false);
        await page.unroute('**/api/commands');
        await page.unroute('**/api/state');
        const retry = notice.getByRole('button', { name: 'Retry saved submission', exact: true });
        await retry.click();
        await expect(page.locator('[data-notice="workspace-pending"]')).toHaveCount(0);
        await expect.poll(async () => (await f.state()).seat).toMatchObject({ enabled: true, version: 1 });
        await expect(save).toHaveAttribute('aria-checked', 'true');
        await expect(said).toHaveCount(0);
        await page.evaluate(() => localStorage.setItem('ac.pending.actor.commander', JSON.stringify({ actor: 'commander', previousComment: null, input: { key: 'other-tab', command: { operation: 'discuss', target: { kind: 'main' }, body: 'Written in another tab.', session: null } } })));
        await save.click();
        await expect(said).toContainText('Not saved: an earlier change or message from this browser is not confirmed. Retry it above, then change this again.');
        await expect(save).toHaveAttribute('aria-checked', 'true');
        await retry.click();
        await expect(page.locator('[data-notice="workspace-pending"]')).toHaveCount(0);
        await expect(said).toContainText('Not saved:');
        expect((await f.state()).seat).toMatchObject({ enabled: true, version: 1 });
        await expect(key(page)).toHaveCount(0);
      } finally { await f.closeRouted(page); }
    });
  }

  const offer = (page: Page) => page.getByRole('button', { name: 'Enter an access key', exact: true });
  const connect = async (page: Page, value: string) => { await key(page).fill(value); await page.getByRole('button', { name: 'Connect', exact: true }).click(); };
  const rejectOnce = (page: Page) => page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }), { times: 1 });
  const tick = (page: Page, seen: () => Promise<boolean>) => expect.poll(async () => { await page.clock.runFor(3000); return seen(); }).toBe(true);

  for (const size of [{ width: 390, height: 844 }, { width: 1280, height: 800 }]) {
    test(`${size.width}px: an identity that keeps failing offers to enter a key and still signs in once it answers`, async ({ page }, info) => {
      const f = new Fixture();
      try {
        await f.start(); await page.clock.install(); await page.setViewportSize(size);
        const form = await watchFormEverDrawn(page);
        let recovered = false;
        const asked = await answers(page, '**/api/identity', [route => recovered ? route.fulfill({ json: { credential: f.token } }) : badGateway(route)]);
        await page.goto(`${f.origin}/agent-company/`);
        await expect(connecting(page)).toBeVisible(); await expect(offer(page)).toHaveCount(0);
        await tick(page, () => offer(page).isVisible());
        expect(asked.count).toBeGreaterThanOrEqual(5); expect(await form()).toBeNull();
        expect((await offer(page).boundingBox())!.height).toBeGreaterThanOrEqual(44);
        await page.screenshot({ path: info.outputPath(`offer-${size.width}.png`) });
        await offer(page).click();
        await connect(page, '0'.repeat(64));
        await expect(page.getByText('The access key was not accepted.')).toBeVisible(); await expect(key(page)).toBeVisible();
        await page.screenshot({ path: info.outputPath(`offered-form-${size.width}.png`) });
        recovered = true; await tick(page, () => board(page).isVisible());
        await expect(key(page)).toHaveCount(0);
      } finally { await f.closeRouted(page); }
    });
  }

  for (const unsent of [false, true]) test(`a rejected key over a shown board offers the key form while the identity keeps failing${unsent ? ', an unconfirmed message included' : ''}`, async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start(); await page.clock.install(); await answers(page, '**/api/identity', [route => route.fulfill({ json: { credential: f.token } }), badGateway]);
      if (unsent) await page.addInitScript(() => localStorage.setItem('ac.pending.actor.commander', JSON.stringify({ input: { key: 'unsent', command: { operation: 'comment' } }, actor: 'commander', previousComment: null })));
      await page.goto(`${f.origin}/agent-company/`); await expect(board(page)).toBeVisible(); await rejectOnce(page); await tick(page, () => offer(page).isVisible()); await offer(page).click();
      await connect(page, f.token); await expect(board(page)).toBeVisible(); await expect(key(page)).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });
});

test('a rejected stored key is named at once and offered again while the identity read cannot connect', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.route('**/api/identity', route => route.abort('connectionrefused'));
    await page.route('**/__stored__', route => route.fulfill({ contentType: 'text/html', body: '<!doctype html>' }));
    await f.openAuthenticated(page, '/agent-company/');
    await page.goto(f.origin + '/__stored__');
    await page.evaluate(good => { for (const key of Object.keys(sessionStorage)) if (sessionStorage.getItem(key) === good) sessionStorage.setItem(key, 'no-longer-valid'); }, f.token);
    await page.goto(f.origin + '/agent-company/');
    const told = page.getByText('The access key was not accepted.');
    await expect(told).toBeVisible();
    const offer = page.getByRole('button', { name: 'Enter an access key', exact: true });
    await expect(offer).toBeVisible({ timeout: 4000 });
    await expect(page.getByLabel('Access key', { exact: true })).toHaveCount(0);
    await offer.click();
    await page.getByLabel('Access key', { exact: true }).fill('also-wrong');
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(told).toBeVisible();
    await page.getByLabel('Access key', { exact: true }).fill(f.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(page.getByRole('textbox', { name: 'New request', exact: true })).toBeVisible();
    await expect(told).toHaveCount(0);
  } finally { await f.closeRouted(page); }
});

test.describe('plain words', () => {
  const test = workspaceTest;
  const sizes = [{ width: 390, height: 844 }, { width: 1280, height: 800 }];
  const open = (browser: Browser, size: { width: number; height: number }) => browser.newContext({ viewport: size, hasTouch: size.width === 390, isMobile: size.width === 390 });
  /** The words on the screen, without what a closed disclosure holds. */
  const seen = (page: Page, selector = '.stage') => page.locator(selector).first().innerText();

  async function company(f: Fixture) {
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: '첫 사용이 도움 없이 되게 해 주세요.', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const source = (await f.state()).comments[0].source;
    const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: '처음 쓰는 사람이 혼자 설치한다', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object as string;
    const work = async (title: string, consumer = 'fixture-codex', session: string | null = null) => (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title, requirements: '1. 실패한 호출을 남긴다.\n2. 원인을 적는다.', consumer, session })).result.object as string;
    return { thread, mission, work };
  }

  for (const size of sizes) {
    test.describe(`at ${size.width}px`, () => {
      test.use({ workspaceSessions: ['fixture-codex', 'fixture-claude'] });
      test('a session without a name of its own is shown by its role, never by its ID', async ({ browser, workspace: f }) => {
        const { thread, mission, work } = await company(f);
        const task = await work('설치 기록을 살핀다', 'fixture-codex', 'fixture-claude');
        await f.apply('fixture-codex', { operation: 'comment', thread, body: '기록을 살피는 일을 시작했습니다.' });
        await f.apply('fixture-claude', { operation: 'comment', thread: task, body: '실패한 호출을 찾았습니다.' });
        const context = await open(browser, size), page = await context.newPage();
        await f.connect(page);
        expect(await seen(page)).not.toContain('fixture-');
        await page.goto(`${f.origin}/agent-company/ac/${encodeURIComponent(`mission:${mission}`)}`);
        await expect(page.locator('.doing')).toContainText('설치 기록을 살핀다');
        await expect(page.locator('.doing')).toContainText('Claude worker');
        expect(await seen(page)).not.toContain('fixture-');
        await page.goto(`${f.origin}/agent-company/ac/${encodeURIComponent(`mission:${mission}`)}/${task}`);
        const said = page.getByRole('article', { name: 'Message from Claude worker', exact: true });
        await expect(page.locator('.pane')).toContainText('실패한 호출을 찾았습니다.');
        await expect(said).toBeVisible();
        expect(await seen(page, '.pane')).not.toContain('fixture-');
        // The ID stays one tap away for whoever needs the record.
        await said.getByLabel('Message options').click();
        await expect(said.locator('.source')).toContainText('Agent-authored message by fixture-claude');
        // Another session takes the role over: the past main is marked, and a registered label is kept as written.
        await f.apply('fixture-codex', { operation: 'bind', commission: (await f.state()).commissions[0].id, generation: 1, session: 'fixture-claude', reason: 'Hand the role over', evidence: [{ reference: 'fixture', observation: 'The next owner is registered' }] });
        const names = (await f.state()).sessions.map(s => [s.id, s.label, s.name]);
        expect(names).toEqual([['fixture-claude', 'fixture-claude', 'main'], ['fixture-codex', 'fixture-codex', 'former main']]);
        await context.close();
      });
    });
  }
});
