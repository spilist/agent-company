import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test, expect, type Page, type Response } from '@playwright/test';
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

const pane = (page: Page) => page.getByRole('complementary', { name: 'Selected conversation', exact: true });
const answered = (page: Page, view: string, id: string) => page.waitForResponse(async (response: Response) =>
  response.url().endsWith('/api/state') && response.request().headers()['ac-view'] === view && response.status() === 200 && (await response.text()).includes(id));

async function kept() {
  const f = new Fixture(); f.viewWait = '0';
  await f.start();
  // The commander writes and another session reads: a reader's own write is never answered with an older view.
  f.token = readFileSync(join(f.store, 'credentials/fixture-codex.key'), 'utf8').trim();
  const discuss = async (body: string): Promise<string> => (await f.apply('commander', { operation: 'discuss', target: { kind: 'session', id: 'fixture-codex' }, body, session: null })).result.thread;
  return { f, discuss };
}

test('a new conversation opens from its address for a session whose board was kept before it', async ({ page }) => {
  const { f, discuss } = await kept();
  try {
    await f.openAuthenticated(page);
    await f.whole(page);
    await page.goto('about:blank');
    const id = await discuss('Said while nobody looked.');
    await f.openAuthenticated(page, `/agent-company/other/${id}`);
    await expect(pane(page)).toContainText('Said while nobody looked.');
    await expect(page.getByRole('status').filter({ hasText: 'Not found' })).toHaveCount(0);
  } finally { await f.close(); }
});

test('the full board a phone asks for is no older than the first view it shows', async ({ browser }) => {
  const { f, discuss } = await kept();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await discuss('Here from the start.');
    await phone.request.get(`${f.origin}/agent-company/api/state`, { headers: { 'AC-View': 'board', Authorization: `Bearer ${f.token}` } });
    const page = await phone.newPage();
    await f.openAuthenticated(page);
    const more = page.getByRole('button', { name: 'Open goals and conversations', exact: true });
    await expect(more).toBeVisible();
    const shown = page.waitForResponse(response => response.request().headers()['ac-view'] === 'first' && response.status() === 200);
    const id = await discuss('Came while the phone was open.');
    await shown;
    const board = page.waitForResponse(response => response.request().headers()['ac-view'] === 'board');
    await more.click();
    expect(await (await board).text()).toContain(id);
  } finally { await phone.close(); await f.close(); }
});

test('a reload may show the kept board and then takes the newer one by itself', async ({ page }) => {
  const { f, discuss } = await kept();
  try {
    await f.openAuthenticated(page);
    await f.whole(page);
    await page.goto('about:blank');
    const id = await discuss('Said before the reload.');
    const first = page.waitForResponse(response => response.request().headers()['ac-view'] === 'board');
    const newer = answered(page, 'board', id);
    await f.openAuthenticated(page);
    expect((await first).headers()['ac-stale']).toBe('1');
    await newer;
    await expect(page.locator(`[data-thread="${id}"]`)).toHaveCount(1);
  } finally { await f.close(); }
});
