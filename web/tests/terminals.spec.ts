import { test, expect, type Page } from '@playwright/test';
import { resolve } from 'node:path';
import type { Workspace } from '../src/workspace.ts';

const pane = (agent: string) => ({ pane: '%1', target: 'work:0.0', agent, cwd: '/work/project', state: 'idle', pending_questions: 0 });
type Host = { name: string; sessions: unknown[] | null };

async function terminals(page: Page, width: number, answer: () => Host[] | 'abort', observe: () => boolean = () => true) {
  const data = { schema: 'ac.workspace.v3', actor: 'commander', waiting: [], sessions: [], grants: [], commissions: [], questions: [], decisions: [], interpretations: [], frames: [], threads: [], goals: [], links: [], repositories: [], boards: { no_area: { goals: 0, threads: 0 }, list: [] }, comments: [], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] }, delivery: { attempts: [], receivers: [], pending: [] }, wip: { max_open_goals: 5, open_goals: 0, full: false }, retro: { time_kst: '09:00', period_hours: 24, latest: null }, journal: { schema: 'ac.journal.v1', store: 'test-only', observed_at: '2026-12-14T00:00:00.000Z', missions: [], tasks: [] }, overlord: 'https://overlord.test' } as unknown as Workspace;
  const asked: string[] = [];
  await page.clock.install();
  await page.setViewportSize({ width, height: 844 });
  await page.route('https://workspace.test/agent-company/**', async route => {
    const path = new URL(route.request().url()).pathname.slice('/agent-company/'.length);
    if (path === 'api/state') await (observe() ? route.fulfill({ json: data }) : route.abort('failed'));
    else if (path === 'api/sidebar') { asked.push(path); const hosts = answer(); await (hosts === 'abort' ? route.abort('aborted') : route.fulfill({ json: { hosts } })); }
    else if (path === 'api/quotas') await route.fulfill({ json: { updated_at: Date.now(), accounts: [] } });
    else if (path.startsWith('api/')) await route.fulfill({ status: 404 });
    else await route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') || path === 'theme-init.js' ? path : 'index.html') });
  });
  await page.goto('https://workspace.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('test');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await open(page, width);
  return asked;
}

async function open(page: Page, width: number) {
  if (width < 900) await page.getByRole('button', { name: 'Boards and decisions' }).click();
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
}

const machine = (page: Page, name: string) => page.getByLabel('Overlord terminals').locator('.machine').filter({ has: page.getByRole('button', { name: `Actions for ${name}`, exact: true }) });

for (const width of [390, 1280]) test(`every Overlord host opens its own pane and tells empty from unknown at ${width}px`, async ({ page }, info) => {
  const hosts: Host[] = [{ name: 'here', sessions: [pane('codex')] }, { name: 'far', sessions: [pane('claude')] }, { name: 'idle', sessions: [] }, { name: 'asleep', sessions: null }];
  await terminals(page, width, () => hosts);
  const list = page.getByLabel('Overlord terminals');
  for (const host of ['here', 'far']) await expect(list.locator(`[data-tree-id="${host}|%1"]`)).toBeVisible();
  await expect(list.locator('.tree-pane.row.stale')).toHaveCount(0);
  await expect(machine(page, 'here')).not.toContainText('unavailable');
  await expect(machine(page, 'idle')).not.toContainText('unavailable');
  await expect(list.locator('.empty-host .proj')).toHaveText(['no panes']);
  await expect(machine(page, 'asleep')).toContainText('unavailable');
  await expect(list.getByText('New session')).toHaveCount(0);
  await page.screenshot({ path: info.outputPath(`terminals-${width}.png`) });

  // A host that stops answering keeps its panes until it has missed three readings, as in Overlord.
  hosts[1] = { name: 'far', sessions: null };
  for (let misses = 1; misses < 3; misses++) {
    await page.clock.runFor(5000);
    await expect(machine(page, 'far')).not.toContainText('unavailable');
    await expect(list.locator('[data-tree-id="far|%1"]')).not.toHaveClass(/stale/);
  }
  await page.clock.runFor(5000);
  await expect(machine(page, 'far')).toContainText('unavailable');
  await expect(list.locator('[data-tree-id="far|%1"]')).toHaveClass(/stale/);
  await expect(list.locator('[data-tree-id="here|%1"]')).not.toHaveClass(/stale/);
  await expect(list.locator('[data-tree-id="far|%1"]')).toHaveCSS('opacity', '0.4');
  await page.screenshot({ path: info.outputPath(`terminals-${width}-far-unavailable.png`) });
});

test('the same pane number on two hosts opens each host and returns, with no credential sent', async ({ page }) => {
  await terminals(page, 390, () => [{ name: 'here', sessions: [pane('codex')] }, { name: 'far', sessions: [pane('claude')] }]);
  const from = new URL(page.url());
  const sent: (string | undefined)[] = [];
  await page.route('https://overlord.test/**', route => { sent.push(route.request().headers()['authorization']); return route.fulfill({ body: `<a href="${from.href}">Board</a>`, contentType: 'text/html' }); });
  for (const host of ['far', 'here']) {
    await page.getByLabel('Overlord terminals').locator(`[data-tree-id="${host}|%1"]`).click();
    await expect(page).toHaveURL(`https://overlord.test/t/${host}/1?from=${encodeURIComponent(from.origin + from.pathname)}`);
    await page.getByRole('link', { name: 'Board' }).click();
    await expect(page).toHaveURL(from.href);
    await open(page, 390);
  }
  expect(sent).toEqual([undefined, undefined]);
});

test('leaving for a terminal shows no outage', async ({ page }) => {
  let next: 'abort' | null = null;
  const asked = await terminals(page, 390, () => next ?? [{ name: 'here', sessions: [pane('codex')] }]);
  const list = page.getByLabel('Overlord terminals');
  await expect(list.locator('[data-tree-id="here|%1"]')).toBeVisible();
  // The navigation is dropped, so the page stays to be looked at while its requests are aborted.
  await page.route('https://overlord.test/**', route => route.abort('aborted'));
  await list.locator('[data-tree-id="here|%1"]').click({ noWaitAfter: true });
  next = 'abort';
  for (let i = 0; i < 3; i++) await page.clock.runFor(5000);
  await expect.poll(() => asked.length).toBeGreaterThanOrEqual(4);
  await expect(list.locator('[data-tree-id="here|%1"]')).not.toHaveClass(/stale/);
  await expect(list).not.toContainText('unavailable');
});

test('Terminals asks once per reading whatever the host count, and not at all once closed', async ({ page }) => {
  const asked = await terminals(page, 1280, () => [{ name: 'a', sessions: [pane('codex')] }, { name: 'b', sessions: [pane('codex')] }, { name: 'c', sessions: [] }]);
  await expect(page.getByLabel('Overlord terminals').locator('[data-tree-id="b|%1"]')).toBeVisible();
  await page.clock.runFor(10_000);
  await expect.poll(() => asked.length).toBe(3);
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
  await expect(page.getByLabel('Overlord terminals')).toHaveCount(0);
  await page.clock.runFor(30_000);
  expect(asked.length).toBe(3);
});

test('a request cancelled by opening a terminal shows no disconnection, while a real outage still does', async ({ page }) => {
  let lost = 0;
  await terminals(page, 390, () => [{ name: 'here', sessions: [pane('codex')] }], () => lost-- <= 0);
  const banner = page.getByText('Disconnected · showing last observation');
  await expect(page.getByLabel('Overlord terminals').locator('[data-tree-id="here|%1"]')).toBeVisible();
  // Any moment the banner is drawn counts, however briefly.
  await page.evaluate(() => new MutationObserver(() => { if (document.body.textContent?.includes('Disconnected')) document.body.dataset.flashed = 'yes'; }).observe(document.body, { subtree: true, childList: true, characterData: true }));
  // Safari cancels the observation in flight as the terminal starts to load; the next one answers.
  lost = 1;
  await page.clock.runFor(3000);
  await expect.poll(() => lost).toBe(0);
  await page.clock.runFor(1000);
  await expect.poll(() => lost).toBe(-1);
  await page.clock.runFor(3000);
  await expect(page.locator('body')).not.toHaveAttribute('data-flashed', 'yes');
  await expect(banner).toHaveCount(0);
  lost = 2;
  await page.clock.runFor(3000);
  await page.clock.runFor(1000);
  await expect(banner).toBeVisible();
});
