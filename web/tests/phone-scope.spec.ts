import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

type Read = { view: string; scope: string; refresh: string; status: number };

async function goal(f: Fixture, page: Page) {
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll(); await f.frame(thread);
  const source = (await f.state()).comments[0].source;
  const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'Original installation mission', intent: 'Own installation failures.', source, reason: 'Interpret the original request' })).result.object as string;
  await f.apply('commander', { operation: 'place_goal', mission, area: 'board', previous: null, reason: 'Short navigation label.', mission_revision: 1, display_title: 'First use works' });
  const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
  return { mission, task };
}

async function history(f: Fixture, from: number, count: number) {
  for (let n = from; n < from + count; n++) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Old matter ${n} ${'history '.repeat(1500)}`, session: null });
}

async function bytes(page: Page, f: Fixture, headers: Record<string, string>) {
  const response = await page.request.get(`${f.origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${f.token}`, 'Accept-Encoding': 'identity', ...headers } });
  expect(response.status()).toBe(200);
  return (await response.body()).length;
}

test('a phone opens a goal and its conversation by that board alone on a slow line, with no reconnect while the board is prepared', async ({ browser }, info) => {
  test.setTimeout(150000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    const setup = await phone.newPage();
    await f.connect(setup);
    const { mission, task } = await goal(f, setup);
    await setup.close();
    await history(f, 0, 12);
    const key = `mission:${mission}`;
    const scoped = { 'AC-View': 'board', 'AC-Refresh': '1', 'AC-Scope': key };
    const page = await phone.newPage();
    const small = await bytes(page, f, scoped), whole = await bytes(page, f, { 'AC-View': 'board' });
    await history(f, 12, 12);
    expect(await bytes(page, f, scoped)).toBeLessThanOrEqual(small * 1.02);
    expect(await bytes(page, f, { 'AC-View': 'board' })).toBeGreaterThan(whole * 1.5);
    expect(small * 3).toBeLessThan(whole);

    const reads: Read[] = [];
    page.on('request', request => { if (request.url().endsWith('/api/state')) { const h = request.headers(); reads.push({ view: h['ac-view'] ?? 'full', scope: h['ac-scope'] ?? '', refresh: h['ac-refresh'] ?? '', status: 0 }); } });
    let building = 2, firstBuilding = 1;
    await page.route('**/api/state', async route => {
      const headers = route.request().headers();
      if (headers['ac-view'] === 'first' && headers['ac-wait'] === 'bounded' && firstBuilding > 0) { firstBuilding--; return route.fulfill({ status: 503, headers: { 'Retry-After': '3' }, json: { building: true, error: 'still building' } }); }
      if (headers['ac-scope'] && building > 0) { building--; return route.fulfill({ status: 503, headers: { 'Retry-After': '1' }, json: { building: true, error: 'still building' } }); }
      await route.continue();
    });
    const cdp = await phone.newCDPSession(page);
    await cdp.send('Network.enable');
    await cdp.send('Network.emulateNetworkConditions', { offline: false, latency: 300, downloadThroughput: 128 * 1024, uploadThroughput: 64 * 1024 });
    await page.addInitScript(() => {
      const seen: string[] = []; (window as unknown as { seen: string[] }).seen = seen;
      new MutationObserver(() => {
        if (document.querySelector('.stale-bar')) seen.push('reconnecting');
        if (document.getElementById('workspace-access') || document.querySelector('input[aria-label="Access key"], label input[type="password"]')) seen.push('login');
        if ([...document.querySelectorAll('button')].some(b => b.textContent?.trim() === 'Reconnect')) seen.push('reconnect');
      }).observe(document, { subtree: true, childList: true, characterData: true });
    });
    await page.goto(`${f.origin}/agent-company/`);
    await page.getByLabel('Access key', { exact: true }).fill(f.token);
    await page.evaluate(() => document.body.append(document.createElement('i')));
    await expect.poll(() => page.evaluate(() => (window as unknown as { seen: string[] }).seen.includes('login'))).toBe(true);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect.poll(() => firstBuilding, { timeout: 30000 }).toBe(0);
    await expect(page.getByLabel('Access key', { exact: true })).toHaveCount(0);
    await expect(page.getByRole('status').filter({ hasText: 'Open goals and conversations' })).toBeVisible({ timeout: 30000 });
    await page.evaluate(() => { (window as unknown as { seen: string[] }).seen.length = 0; });

    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link').filter({ hasText: /First use works$/ }).first().tap();
    await expect(page.getByRole('heading', { level: 1, name: 'First use works', exact: true })).toBeVisible({ timeout: 30000 });
    await page.getByRole('button', { name: /Observe the installation journey/ }).first().tap();
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await expect(pane).toBeVisible({ timeout: 30000 });
    await f.apply('fixture-codex', { operation: 'comment', thread: task, body: 'An update while the phone reads.' });
    await expect(pane).toContainText('An update while the phone reads.', { timeout: 30000 });
    await pane.getByRole('textbox', { name: 'Message', exact: true }).fill('A reply from the phone.');
    await pane.getByRole('button', { name: 'Send', exact: true }).tap();
    await expect(pane).toContainText('A reply from the phone.', { timeout: 30000 });
    await page.screenshot({ path: info.outputPath('phone-scope-390x844.png') });

    expect(building).toBe(0);
    expect(reads.filter(r => r.view === 'board' && !r.scope), `whole-board reads: ${JSON.stringify(reads)}`).toEqual([]);
    expect(await page.evaluate(() => (window as unknown as { seen: string[] }).seen)).toEqual([]);
    // Search needs every conversation: on one board it reads the whole board once before it answers.
    await pane.getByRole('button', { name: 'Close conversation', exact: true }).tap();
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    const before = reads.length;
    await page.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('Old matter 7');
    await expect(page.getByRole('region', { name: 'Matching conversations', exact: true }).getByRole('link').first()).toContainText('Old matter 7', { timeout: 60000 });
    expect(reads.slice(before).filter(r => r.view === 'board' && !r.scope).length).toBe(1);
    expect(reads.filter(r => r.scope).every(r => r.scope === key && r.refresh === '1')).toBe(true);
  } finally { await phone.close(); await f.close(); }
});

test('Home on a phone drops a board read still on its way', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    const setup = await phone.newPage();
    await f.connect(setup);
    await goal(f, setup);
    await setup.close();
    const page = await phone.newPage();
    let release: () => void = () => {};
    const held = new Promise<void>(resolve => { release = resolve; });
    let scoped = 0;
    await page.route('**/api/state', async route => { if (route.request().headers()['ac-scope']) { scoped++; await held; } await route.continue().catch(() => {}); });
    await page.goto(`${f.origin}/agent-company/`);
    await page.getByLabel('Access key', { exact: true }).fill(f.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    const firstView = page.getByRole('status').filter({ hasText: 'Open goals and conversations' });
    await expect(firstView).toBeVisible();
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link').filter({ hasText: /First use works$/ }).first().tap();
    await expect.poll(() => scoped).toBe(1);
    await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).tap();
    release();
    await page.waitForTimeout(1500);
    await expect(firstView).toBeVisible();
    await expect(page.getByRole('heading', { level: 1, name: 'First use works', exact: true })).toHaveCount(0);
    await expect(page.getByLabel('Access key', { exact: true })).toHaveCount(0);
  } finally { await phone.close(); await f.close(); }
});
