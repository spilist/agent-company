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
    const thread = await f.say(page, 'Give this conversation an address.');
    await expect(page).toHaveURL(`${root}main/${thread}`);
    await page.reload();
    await expect(pane(page)).toContainText('Give this conversation an address.');
    await expect(page).toHaveURL(`${root}main/${thread}`);
    expect(await page.evaluate(() => localStorage.getItem('ac.canvas'))).toBe('{"depth":"working"}');
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await expect(page).toHaveURL(root);
    await page.goBack();
    await expect(pane(page)).toBeVisible();
    await expect(page).toHaveURL(`${root}main/${thread}`);
    await page.getByRole('link', { name: 'Agent Company', exact: true }).click();
    await expect(pane(page)).toHaveCount(0);
    await expect(page).toHaveURL(root);

    const entries = await page.evaluate(() => history.length);
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'session', id: 'fixture-codex' }, body: 'A conversation on another board.', session: null })).result.thread;
    await expect(page.locator(`[data-thread="${other}"]`)).toBeVisible();
    expect(await page.evaluate(() => history.length)).toBe(entries);
    const phone = await device();
    await phone.goto(root);
    const before = await phone.evaluate(() => history.length);
    await phone.goto(`${root}main/${other}`);
    await expect(pane(phone)).toContainText('A conversation on another board.');
    await expect(phone).toHaveURL(`${root}session:fixture-codex/${other}`);
    expect(await phone.evaluate(() => history.length)).toBe(before + 1);
    await phone.goto(`${root}session%3Afixture-codex`);
    await expect(phone.getByRole('region', { name: 'fixture-codex whiteboard', exact: true })).toBeInViewport();
    await expect(pane(phone)).toHaveCount(0);
    await expect(phone).toHaveURL(`${root}session:fixture-codex`);
    await phone.locator(`[data-thread="${thread}"] .note-content`).click();
    await expect(phone).toHaveURL(`${root}main/${thread}`);
    await phone.goBack();
    await expect(pane(phone)).toHaveCount(0);
    await expect(phone).toHaveURL(`${root}session:fixture-codex`);

    for (const address of ['main/no-such-conversation', 'session:nobody']) {
      await phone.goto(root + address);
      await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toBeVisible();
      await expect(phone.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
      await expect(pane(phone)).toHaveCount(0);
    }
    await phone.getByRole('button', { name: 'Go to the boards', exact: true }).click();
    await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toHaveCount(0);
    await expect(phone).toHaveURL(root);
    await phone.getByRole('button', { name: 'New post-it on fixture-codex', exact: true }).click();
    await expect(phone).toHaveURL(`${root}session:fixture-codex`);
    await phone.getByRole('button', { name: 'New post-it on Everything else', exact: true }).click();
    await expect(phone).toHaveURL(root);
    await phone.goBack();
    await expect(phone).toHaveURL(`${root}session:fixture-codex`);
    const html = { accept: 'text/html' };
    expect((await phone.request.get(`${root}api/nothing`, { headers: html })).status()).toBe(404);
    for (const accept of ['*/*', 'application/json']) expect((await phone.request.get(`${root}main/${thread}`, { headers: { accept } })).status()).toBe(404);
    expect((await phone.request.get(`${root}_app/version.json`, { headers: html })).headers()['content-type']).toContain('json');
  } finally { await f.close(); }
});
