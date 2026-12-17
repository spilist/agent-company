import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('a board and a conversation each have an address that survives reload, another device, back and a stale board', async ({ browser }) => {
  const f = new Fixture(); f.commanderLogin = 'commander@fixture.test';
  try {
    await f.start();
    const root = `${f.origin}/agent-company/`;
    const device = async () => (await browser.newContext({ extraHTTPHeaders: { 'Tailscale-User-Login': 'commander@fixture.test', 'X-Forwarded-For': '100.64.0.1' } })).newPage();
    const pane = (page: Page) => page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const page = await device();
    await page.goto(root);
    if (process.platform !== 'linux') await f.connect(page);
    const thread = await f.say(page, 'Give this conversation an address.');
    await expect(page).toHaveURL(`${root}other/${thread}`);
    await page.reload();
    await expect(pane(page)).toContainText('Give this conversation an address.');
    await expect(page).toHaveURL(`${root}other/${thread}`);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await expect(page).toHaveURL(`${root}other`);
    await page.goBack();
    await expect(pane(page)).toBeVisible();
    await expect(page).toHaveURL(`${root}other/${thread}`);
    await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();
    await expect(pane(page)).toHaveCount(0);
    await expect(page).toHaveURL(root);

    const entries = await page.evaluate(() => history.length);
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'session', id: 'fixture-codex' }, body: 'A conversation on another board.', session: null })).result.thread;
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true }).locator('[data-thread]')).toHaveCount(2);
    expect(await page.evaluate(() => history.length)).toBe(entries);
    const phone = await device();
    await phone.goto(root);
    if (process.platform !== 'linux') await f.connect(phone);
    const before = await phone.evaluate(() => history.length);
    await phone.goto(`${root}other/${other}`);
    await expect(pane(phone)).toContainText('A conversation on another board.');
    await expect(phone).toHaveURL(`${root}other/${other}`);
    expect(await phone.evaluate(() => history.length)).toBe(before + 1);
    await phone.goto(`${root}other`);
    await expect(phone.getByRole('region', { name: 'Everything else zoomed in', exact: true })).toBeInViewport();
    await expect(pane(phone)).toHaveCount(0);
    await expect(phone).toHaveURL(`${root}other`);
    await phone.locator(`[data-thread="${thread}"] .note-content`).click();
    await expect(phone).toHaveURL(`${root}other/${thread}`);
    await phone.goBack();
    await expect(pane(phone)).toHaveCount(0);
    await expect(phone).toHaveURL(`${root}other`);

    for (const address of ['main/no-such-conversation', 'session:nobody']) {
      await phone.goto(root + address);
      await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toBeVisible();
      await expect(phone.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
      await expect(pane(phone)).toHaveCount(0);
    }
    await phone.getByRole('button', { name: 'Go to the boards', exact: true }).click();
    await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toHaveCount(0);
    await expect(phone).toHaveURL(root);
    await phone.getByRole('region', { name: 'Everything else whiteboard', exact: true }).getByRole('link', { name: 'Everything else', exact: true }).click();
    await expect(phone).toHaveURL(`${root}other`);
    await phone.getByRole('link', { name: 'Company', exact: true }).click();
    await expect(phone).toHaveURL(root);
    await phone.goBack();
    await expect(phone).toHaveURL(`${root}other`);
    const html = { accept: 'text/html' };
    expect((await phone.request.get(`${root}api/nothing`, { headers: html })).status()).toBe(404);
    for (const accept of ['*/*', 'application/json']) expect((await phone.request.get(`${root}other/${thread}`, { headers: { accept } })).status()).toBe(404);
    const version = await phone.request.get(`${root}_app/version.json`, { headers: html });
    expect(version.headers()['content-type']).toContain('json');
    const script = await phone.evaluate(() => performance.getEntriesByType('resource').find(e => e.name.includes('/_app/immutable/') && e.name.endsWith('.js'))!.name);
    const asset = await phone.request.get(script, { headers: { 'accept-encoding': 'gzip' } });
    expect(asset.headers()['content-encoding']).toBe('gzip');
    expect(asset.headers()['cache-control']).toContain('immutable');
    for (const response of [version, await phone.request.get(`${root}api/state`), await phone.request.get(`${root}_app/immutable/missing.js`, { headers: html })]) {
      expect(response.headers()['cache-control']).toBe('no-store');
    }
  } finally { await f.close(); }
});
