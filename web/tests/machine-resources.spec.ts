import { expect, type Page, type Route } from '@playwright/test';
import { workspaceTest as test, type Fixture } from './workspace-fixture.ts';
import { resources, series } from '../src/machine-resources.ts';

const names = ['desk', 'server', 'team-macbookpro'];
const now = 1_800_000_000_000;
const sample = (minutes: number, cpu: number | null, mem = 61) =>
  ({ at: now - minutes * 60_000, seq: 100 - minutes, cpu, mem, gpu: null });
const feed = (free = 9) => ({
  read_at_ms: now,
  hosts: names.map((host, i) => ({
    host, local: i === 0,
    slots: i === 0 ? { held: 7, total: 10 } : null,
    peer_starts: i === 0 ? null : { registered: 3, reserved: i - 1 },
    metrics: {
      mem_total: 32e9, disk: { available: free * 1e9, total: 100e9 },
      samples: [sample(15, 5), sample(14, 45), sample(10, 31),
        ...i === 1 ? [] : [sample(1, null), sample(0, i ? 0 : 51)]],
    },
  })),
});

async function connect(page: Page, f: Fixture, handle: (route: Route) => Promise<void>) {
  const state = await f.state();
  await page.route('**/api/state', async route => {
    const checked_at = Date.now();
    const agents = ['pi', 'agy', 'codex'].map(name => ({
      name, label: name, availability: 'Fit', profile: 'recognized', pickup: 'off', last: null, test: null,
    }));
    const machines = names.map((host, i) => ({ host, local: i === 0, checked_at, fresh: true, agents }));
    const seat = { machines, enabled: true, skip: [], version: 1, reason: null };
    await route.fulfill({ json: { ...state, seat, overlord: f.origin } });
  });
  await page.route('**/api/sidebar', route => route.fulfill({ json: { hosts: [] } }));
  await page.route('**/api/quotas', route => route.fulfill({ json: { updated_at: now, accounts: [] } }));
  await page.route('**/api/machine-resources', route => {
    const req = route.request();
    expect(req.headers()['authorization'] === 'Bearer ' + f.token).toBe(true);
    expect(req.url()).toBe(f.origin + '/agent-company/api/machine-resources');
    return handle(route);
  });
  await f.connect(page);
  return page.getByRole('button', { name: 'Machines', exact: true });
}

test('gaps and clock errors never shift old measurements onto the current minute', () => {
  const earlier = series([sample(15, 2), sample(14, 80), sample(10, 3)], 'cpu', now);
  expect(earlier.value).toBeNull();
  expect(earlier.line).toBe('M0 98h0L20 20M100 97h0');
  expect(series([sample(1, null), sample(0, 0)], 'cpu', now).value).toBe(0);
  expect(series([sample(0, 7), sample(-1, 27)], 'cpu', now)).toMatchObject({ value: null, stale: true });
  const snapshot = feed();
  snapshot.hosts[1]!.metrics.samples.reverse();
  const { hosts } = resources(snapshot);
  expect(hosts[1]?.metrics).toBeNull();
  expect(hosts[2]?.metrics?.disk?.available).toBe(9e9);
});

for (const width of [390, 1280]) {
  test(`same scale, three machines and one set of account limits at ${width}px`, async ({ browser, workspace }, info) => {
    const page = await browser.newPage({ viewport: { width, height: width === 390 ? 664 : 800 },
      isMobile: width === 390, hasTouch: width === 390, colorScheme: width === 390 ? 'dark' : 'light' });
    try {
      let polls = 0;
      const button = await connect(page, workspace, route => {
        ++polls;
        return route.fulfill({ json: feed() });
      });
      expect(polls).toBe(0);
      await button.click();
      const panel = page.getByRole('dialog', { name: 'Machines', exact: true });
      const rows = panel.locator('[data-resource]');
      await expect(rows).toHaveCount(3);
      for (const row of await rows.all()) await expect(row).toBeInViewport({ ratio: 1 });
      const cpu = rows.locator('[data-metric="cpu"]');
      await expect(cpu.nth(0)).toContainText('51%');
      await expect(cpu.nth(1)).toContainText('—');
      await expect(cpu.nth(2)).toContainText('0%');
      await expect(rows.nth(0)).toContainText('7/10 slots held');
      await expect(rows.nth(0)).toContainText('32 GB total');
      await expect(rows.nth(1)).toContainText('3 registered · 0 reserved');
      await expect(rows.nth(1)).toContainText('Stale');
      await expect(rows.nth(1)).not.toContainText('slots held');
      await expect(rows.nth(2).locator('[data-metric="gpu"]')).toContainText('No data');
      const boxes = await cpu.evaluateAll(cells => cells.map(cell => cell.getBoundingClientRect().x));
      expect(new Set(boxes).size).toBe(1);
      expect(await panel.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
      await page.screenshot({ path: info.outputPath('resources.png') });
      await panel.getByRole('button', { name: 'Account limits', exact: true }).click();
      await expect(panel.getByRole('heading', { name: 'Account limits' })).toBeInViewport();
      await panel.getByRole('button', { name: 'Resources', exact: true }).click();
      await expect(rows.nth(0)).toBeInViewport({ ratio: 1 });
      await page.keyboard.press('Escape');
      await expect(panel).toBeHidden();
    } finally { await page.close(); }
  });
}

test('resource polling discards late reads, refreshes disk independently and stops on close', async ({ page, workspace }) => {
  await page.clock.install();
  let calls = 0;
  let release!: () => void;
  const held = new Promise<void>(resolve => { release = resolve; });
  const button = await connect(page, workspace, async route => {
    const count = ++calls;
    if (count === 2) await held;
    if (count === 4 || count === 6) return route.fulfill({ status: count === 4 ? 503 : 403 });
    const snapshot = feed(count);
    if (count === 5) Object.assign(snapshot.hosts[0]!, { metrics: null });
    await route.fulfill({ json: snapshot });
  });
  await button.click();
  const rows = page.locator('[data-resource]');
  const disk = rows.first().locator('.space strong');
  await expect(disk).toHaveText('1 GB');
  await page.clock.fastForward(16_000);
  await expect.poll(() => calls).toBe(2);
  const visible = (active: boolean) => page.evaluate(on => {
    Object.defineProperty(document, 'hidden', { value: !on, configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
  }, active);
  await visible(false);
  await expect(rows).toHaveCount(0);
  await page.clock.fastForward(60_000);
  expect(calls).toBe(2);
  await visible(true);
  await expect(disk).toHaveText('3 GB');
  release();
  await page.clock.fastForward(16_000);
  await expect(page.getByText('Resources unavailable · retrying')).toBeVisible();
  await expect(rows).toHaveCount(0);
  await page.clock.fastForward(16_000);
  await expect(rows.first()).toContainText('No response');
  await expect(rows.first()).toContainText('7/10 slots held');
  await expect(rows.last().locator('.space strong')).toHaveText('5 GB');
  await page.clock.fastForward(16_000);
  await expect(page.getByText('Commander access required', { exact: true })).toBeVisible();
  await expect(rows).toHaveCount(0);
  await page.getByRole('button', { name: 'Close machines' }).click();
  await page.clock.fastForward(60_000);
  expect(calls).toBe(6);
});
