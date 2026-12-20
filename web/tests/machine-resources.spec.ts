import { expect, type Page, type Route } from '@playwright/test';
import { workspaceTest as test, type Fixture } from './workspace-fixture.ts';
import { resources, series } from '../src/machine-resources.ts';
import type { Machine } from '../src/workspace.ts';

const names = ['desk', 'server', 'team-macbookpro'];
const clis = ['pi', 'agy', 'codex'];
const now = Date.now();
const sample = (minutes: number, cpu: number | null, end = now) =>
  ({ at: end - minutes * 60_000, seq: 100 - minutes, cpu, mem: 61, gpu: null });
const feed = (free = 9, end = now, roster = names) => ({
  read_at_ms: end,
  hosts: roster.map((host, i) => ({
    host, local: i === 0,
    slots: i === 0 ? { held: 7, total: 10 } : null,
    peer_starts: i === 0 ? null : { registered: 3, reserved: i - 1 },
    metrics: {
      mem_total: 32e9, disk: { available: free * 1e9, total: 100e9 },
      samples: [sample(15, 5, end), sample(14, 45, end), sample(10, 31, end),
        ...i === 1 ? [] : [sample(1, null, end), sample(0, i ? 0 : 51, end)]],
    },
  })),
});

function survey(checked_at: number, withHistory = false): Machine[] {
  return names.map((host, i) => ({
    host, local: i === 0, checked_at, fresh: true,
    agents: clis.map(name => ({
      name, label: name, availability: 'Fit', profile: 'recognized', pickup: 'off', test: null,
      last: withHistory && i === 2 && name === 'pi'
        ? { task: 'earlier', report: 'old-report', reported_at: new Date(checked_at - 60000).toISOString(), seat_start: null }
        : null,
    })),
  }));
}

async function connect(page: Page, f: Fixture, handle: (route: Route) => Promise<void>,
  machinesAtRead = () => survey(Date.now())) {
  const state = await f.state();
  await page.route('**/api/state', async route => {
    const machines = machinesAtRead();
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
        const snapshot = feed();
        Object.assign(snapshot.hosts[0]!, { activity: { working: 2, waiting: 1, idle: 3, unknown: 4, other: 5 } });
        Object.assign(snapshot.hosts[1]!, { activity: { working: 0, waiting: 0, idle: 0, unknown: 0, other: 0 } });
        return route.fulfill({ json: snapshot });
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
      await expect(rows.nth(0).locator('.activity > *')).toHaveText(['2 working', '1 waiting', '3 idle', '4 unknown', '5 unregistered']);
      await expect(rows.nth(0)).toContainText('3 ready');
      await expect(rows.nth(1).locator('.activity')).toHaveText('No agent windows');
      await expect(rows.nth(2).locator('.activity')).toHaveText('Activity unknown');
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
  await visible(page, false);
  await expect(rows).toHaveCount(0);
  await page.clock.fastForward(60_000);
  expect(calls).toBe(2);
  await visible(page, true);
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

function visible(page: Page, active: boolean) {
  return page.evaluate(on => {
    Object.defineProperty(document, 'hidden', { value: !on, configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
  }, active);
}

function allowances(checked_at: number) {
  return {
    updated_at: checked_at, accounts: [],
    surveys: names.flatMap((host, i) => clis.filter((_, j) => i !== j).map(cli => ({
      host, cli, checked_at, fresh: true, quota: { updated_at: checked_at, positive: true },
    }))),
  };
}

const agents = (page: Page) => page.locator('[data-navigation="Agents"]');
const inventory = (page: Page) => agents(page).locator('tbody td button');
const assignments = (page: Page) => page.locator('[data-resource] .assignment');

async function checkEvidence(page: Page, phase: string, confirmed: 'OK' | 'Unconfirmed' | 'Stale') {
  const cells = inventory(page);
  await expect(cells).toHaveCount(9);
  const observed = await cells.evaluateAll(buttons => Object.fromEntries(buttons.map(button => {
    const [key, status] = button.getAttribute('aria-label')!.split(', ');
    const mark = button.querySelector<HTMLElement>('.sample');
    const described = document.getElementById(button.getAttribute('aria-describedby') ?? '');
    const visible = mark?.checkVisibility() ? mark.innerText.trim().split(/\s+/)[0] : 'Missing';
    return [key, [status, visible, !!mark && described?.contains(mark)]];
  })));
  const expected = Object.fromEntries(names.flatMap((host, i) => clis.map((cli, j) =>
    [host + ' ' + cli, ['Ready', i === j ? 'Unconfirmed' : confirmed, true]])));
  expect.soft(observed, phase).toEqual(expected);
}

test('Agents distinguishes nine ready CLIs from six measured allowances through delays and failures', async ({ page, workspace }) => {
  const checked = Date.now();
  await page.clock.install({ time: checked });
  const button = await connect(page, workspace, route => route.fulfill({ json: feed(9, checked) }), () => survey(checked));
  const held = Promise.withResolvers<void>();
  let calls = 0;
  await page.route('**/api/quotas', async route => {
    const call = ++calls;
    if (call === 1) await held.promise;
    if (call === 1 || call === 3) return route.fulfill({ status: 503 });
    return route.fulfill({ json: allowances(checked) });
  });
  await button.click();
  await page.getByRole('button', { name: 'Agents', exact: true }).click();
  const error = page.locator('[data-notice="sidebar-quota-error"]');
  try {
    await expect.poll(() => calls).toBe(1);
    await checkEvidence(page, 'first read pending', 'Unconfirmed');
  } finally { held.resolve(); }
  await expect(error).toContainText('refresh failed');
  await checkEvidence(page, 'first read failed', 'Unconfirmed');
  await page.clock.fastForward(16000);
  await expect(error).toHaveCount(0);
  await checkEvidence(page, 'recovered', 'OK');
  await page.clock.fastForward(16000);
  await expect(error).toContainText('refresh failed');
  await checkEvidence(page, 'later read failed', 'Stale');
  await visible(page, false);
  await visible(page, true);
  await expect(error).toHaveCount(0);
  await checkEvidence(page, 'resumed', 'OK');
  expect(calls).toBe(4);
});

test('Agents stays selected when the last two sections share the end of the dialog', async ({ page, workspace }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const checked = Date.now();
  const button = await connect(page, workspace, route => route.fulfill({ json: feed(9, checked) }), () => survey(checked));
  await page.route('**/api/quotas', route => route.fulfill({ json: allowances(checked) }));
  await button.click();
  await expect(assignments(page)).toHaveCount(3);
  await expect(inventory(page).locator('.sample')).toHaveCount(9);
  const nav = page.getByRole('navigation', { name: 'Machine sections' });
  const current = nav.locator('[aria-current="location"]');
  for (const name of ['Agents', 'Account limits', 'Agents', 'Resources']) {
    await nav.getByRole('button', { name, exact: true }).click();
    await expect(page.locator(`[data-navigation="${name}"]`)).toBeFocused();
    if (name !== 'Resources') {
      await expect(agents(page).getByRole('heading')).toBeInViewport();
      await expect(page.locator('[data-navigation="Account limits"] h2')).toBeInViewport();
    }
    await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
    await expect.soft(current, 'selected ' + name).toHaveText([name], { timeout: 1200 });
  }
  await page.mouse.move(640, 400);
  await page.mouse.wheel(0, 1400);
  await expect(current).toHaveText(['Account limits']);
  await page.mouse.wheel(0, -1400);
  await expect(current).toHaveText(['Resources']);
});

test('a delayed workspace cannot keep 19-minute surveys ready after two minutes away', async ({ page, workspace }) => {
  let serverNow = Date.now();
  let checked = serverNow - 19 * 60_000;
  await page.clock.install({ time: serverNow });
  const button = await connect(page, workspace,
    route => route.fulfill({ json: feed(9, serverNow) }), () => survey(checked));
  await page.route('**/api/quotas', route => route.fulfill({ json: allowances(checked) }));
  await button.click();
  const positive = inventory(page).locator('.sample').filter({ hasText: /^OK\b/ });
  await expect(assignments(page)).toHaveText(names.map(() => /3 ready/));
  await expect(positive).toHaveCount(6);
  await checkEvidence(page, '19-minute surveys', 'OK');

  const held = Promise.withResolvers<void>();
  let pending = false;
  await page.route('**/api/state', async route => {
    pending = true;
    await held.promise;
    await route.fallback();
  });
  try {
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await expect.poll(() => pending).toBe(true);
    await visible(page, false);
    await expect(assignments(page)).toHaveCount(0);
    serverNow += 2 * 60_000;
    await page.clock.fastForward(2 * 60_000);
    await visible(page, true);
    await expect(assignments(page)).toHaveCount(3);
    await expect(positive).toHaveCount(0);
    await expect.soft(assignments(page), 'expired resource survey').toHaveText(names.map(() => /Survey stale/), { timeout: 1200 });
    await expect.soft(assignments(page).filter({ hasText: /\d+ ready/ })).toHaveCount(0, { timeout: 1200 });
    await expect.soft(agents(page).locator('[data-machine]'), 'expired host headings')
      .toHaveText(names.map(host => new RegExp(host + '.*Stale')), { timeout: 1200 });
    await expect.soft(inventory(page).filter({ hasText: /Ready|\bOK\b/ }), 'expired CLI status').toHaveCount(0, { timeout: 1200 });
  } finally {
    checked = serverNow;
    held.resolve();
  }
  await expect(assignments(page)).toHaveText(names.map(() => /3 ready/));
  await page.clock.fastForward(16_000);
  await expect(positive).toHaveCount(6);
  await checkEvidence(page, 'new board and matching allowances', 'OK');
});

test('a roster change invalidates a departed host even while its survey and work are recent', async ({ page, workspace }) => {
  const checked = Date.now();
  let roster = names;
  let unavailable = false;
  await page.clock.install({ time: checked });
  const button = await connect(page, workspace, route =>
    unavailable ? route.fulfill({ status: 503 }) : route.fulfill({ json: feed(9, checked, roster) }),
    () => survey(checked, true));
  await page.route('**/api/quotas', route => route.fulfill({ json: allowances(checked) }));
  await button.click();
  const departed = names[2]!;
  const heading = agents(page).locator(`[data-machine="${departed}"]`);
  const prior = agents(page).getByRole('button', { name: new RegExp('^' + departed + ' pi,') });
  await expect(assignments(page)).toHaveText(names.map(() => /3 ready/));
  await expect(prior.locator('time')).toBeVisible();
  await expect(prior.locator('.sample')).toContainText('OK');
  roster = [names[0]!, names[1]!, 'new-peer'];
  await page.clock.fastForward(16_000);
  await expect(page.locator('[data-resource="new-peer"] .assignment')).toContainText('No survey');
  await expect(page.locator(`[data-resource="${departed}"]`)).toHaveCount(0);
  await expect(assignments(page)).toHaveText([/3 ready/, /3 ready/, /No survey/]);
  await expect(prior.locator('time'), 'earlier report is still reachable').toBeVisible();
  await expect.soft(heading, 'departed host heading').toContainText(/Stale|Unavailable/, { timeout: 1200 });
  const oldCells = inventory(page).and(agents(page).getByRole('button', { name: new RegExp('^' + departed + ' ') }));
  await expect.soft(oldCells.filter({ hasText: /Ready|\bOK\b/ }), 'departed host evidence').toHaveCount(0, { timeout: 1200 });
  unavailable = true;
  await page.clock.fastForward(16_000);
  await expect(page.getByText('Resources unavailable · retrying')).toBeVisible();
  await expect(heading).toContainText('Stale');
  await expect(prior).toContainText('Unavailable');
  await expect(prior.locator('.sample')).toContainText('Stale');
  unavailable = false;
  roster = names;
  await page.clock.fastForward(16_000);
  await expect(assignments(page)).toHaveText(names.map(() => /3 ready/));
  await expect(heading).toContainText('Checked');
  await checkEvidence(page, 'same surveyed host returns', 'OK');
});

test('a phone shows the tightest account window beside separate machine readings without a hover', async ({ browser, workspace }, info) => {
  const page = await browser.newPage({ viewport: { width: 390, height: 664 }, isMobile: true, hasTouch: true });
  try {
    const checked = Date.now();
    const button = await connect(page, workspace, route => route.fulfill({ json: feed(9, checked) }), () => survey(checked));
    const accounts = clis.map((cli, i) => ({
      id: 'sample-' + i, provider: cli === 'agy' ? 'google' : cli, cli, number: i + 1,
      current: true, updated_at: checked - 2 * 60_000, source: i === 1 ? 'Shared' : 'Local',
      windows: [
        { label: '5h', remaining: 90, resets_at: Math.floor(checked / 1000) + 3600 },
        { label: '7d', remaining: 14 + i, resets_at: Math.floor(checked / 1000) + 125 * 3600 },
      ],
    }));
    await page.route('**/api/quotas', route => route.fulfill({ json: { ...allowances(checked), accounts } }));
    await button.tap();
    await page.getByRole('button', { name: 'Agents', exact: true }).tap();
    const section = agents(page);
    const summaries = section.locator('th .brief');
    await expect(summaries).toHaveCount(3);
    await expect(section.getByText(/Quota shows/)).toBeInViewport({ ratio: 1 });
    await expect(section.getByRole('table')).toBeInViewport({ ratio: 1 });
    await checkEvidence(page, 'machine readings beside account percentages', 'OK');
    for (const [i, account] of accounts.entries()) {
      const summary = summaries.nth(i);
      for (const text of ['7d', (14 + i) + '% left', 'Reset in 5d', account.source, '2m ago']) {
        await expect(summary).toContainText(text);
      }
      await expect(summary).not.toContainText('90%');
    }
    expect(await section.locator('.grid, button').evaluateAll(nodes => nodes.every(el => el.scrollWidth <= el.clientWidth))).toBe(true);
    await page.screenshot({ path: info.outputPath('quota-and-surveys.png') });
    await summaries.nth(1).tap();
    const selected = page.locator('.quota[data-agent="agy"]');
    await expect(selected).toBeFocused();
    await expect(selected).toBeInViewport({ ratio: 1 });
    await expect(selected).toContainText('90%');
    await expect(selected).toContainText('15%');
  } finally { await page.close(); }
});
