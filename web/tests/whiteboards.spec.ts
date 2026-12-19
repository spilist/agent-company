import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64');

/** A goal with two tasks, the second with numbered conditions, and a conversation about each, beside one about nothing. */
async function company(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll();
  const source = (await f.state()).comments[0].source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object;
  const work = async (title: string, requirements: string) => f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goal, mission_revision: 1, title, requirements, consumer: 'fixture-claude', session: null });
  const first = (await work('Observe the journey', '1. The failed caller is kept.\n2. The cause is named.')).result.object;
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
    await expect(page.locator('.conds li')).toHaveCount(3);
    await expect(page.locator('.conds li').nth(1)).toContainText('The cause is named.');
    await expect(page.locator('.doing').first()).toContainText('Observe the journey');
    await expect(page.getByRole('button', { name: /^Open conversation:/ }).first()).toBeVisible();
    const thread = (await f.state()).threads.find(t => t.target.kind === 'task' && t.target.id === first)!.id;
    await page.locator(`article[data-thread="${thread}"] .note-content`).click();
    await expect(page).toHaveURL(`${root}ac/mission:${goal}/${thread}`);
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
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
    await expect(page.locator('.plot').first()).toBeVisible({ timeout: 15000 });
    expect(drawn.some(Boolean), 'the key form was drawn while the identity was being read').toBe(false);
    const keyless = await browser.newContext(); const other = await keyless.newPage();
    await other.goto(`${f.origin}/agent-company/`);
    await expect(other.getByLabel('Access key', { exact: true })).toBeVisible();
  } finally { await f.close(); }
});

test('area cards count placed goals and zoom keeps closed goals behind their own disclosure', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const home = f.origin + '/agent-company/ac';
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
    await expect(page.locator('[data-board="area:ac:conversation"]')).toContainText('0 goals');
    await card.screenshot({ path: info.outputPath('area-card.png') });
    await card.getByRole('link', { name: '화이트보드' }).click();
    const area = page.locator('[data-zoom="area:ac:board"]');
    const active = area.getByRole('link', { name: 'Readable board on a phone' });
    const archived = area.getByRole('link', { name: 'Earlier layout' });
    await expect(active).toBeVisible();
    await expect(archived).toBeHidden();
    await area.screenshot({ path: info.outputPath('area.png') });
    await area.getByText('Closed goals (1)').click();
    await expect(area.locator('li a')).toHaveText(['Readable board on a phone', 'Earlier layout']);
    await expect(area.locator('li .outcome')).toHaveText('Stopped');
    await area.screenshot({ path: info.outputPath('area-expanded.png') });
    await archived.click();
    await expect(page.locator(`[data-zoom="mission:${closed}"]`)).toBeVisible();
    await expect(page.locator(`[data-zoom="mission:${closed}"] [data-goal-outcome]`)).toHaveText('Stopped');
    await page.goBack();
    await active.click();
    await expect(page.locator(`[data-zoom="mission:${open}"]`)).toBeVisible();
  } finally { await f.close(); }
});
