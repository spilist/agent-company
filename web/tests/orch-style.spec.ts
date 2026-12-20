import { test, expect } from '@playwright/test';
import { Fixture, machineBoard, workspaceTest as machines } from './workspace-fixture.ts';
import { resources, series } from '../src/machine-resources.ts';

test('saved boards and the conversation remain readable around a notice and the input of the conversation', async ({ page }, info) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const first = await f.say(page, 'First original conversation and its status');
    const second = await f.say(page, 'Second original conversation and its status');
    await page.getByRole('button', { name: 'Close conversation' }).click();
    await page.evaluate(([a, b]) => localStorage.setItem('ac.board.other', JSON.stringify({ [a]: { x: 0, y: 0 }, [b]: { x: 246, y: 0 } })), [first, second]);
    await page.reload(); await expect(page.getByRole('region', { name: 'Everything else zoomed in', exact: true })).toBeVisible();
    const firstCard = page.locator(`[data-thread="${first}"]`); const secondCard = page.locator(`[data-thread="${second}"]`);
    await expect(firstCard).toHaveAttribute('style', /left: 0px; top: 0px/);
    await expect(secondCard).toHaveAttribute('style', /left: 246px; top: 0px/);
    const geometry = async () => {
      const a = await firstCard.boundingBox(); const b = await secondCard.boundingBox();
      expect(a).not.toBeNull(); expect(b).not.toBeNull();
      expect(a!.x + a!.width <= b!.x || b!.x + b!.width <= a!.x || a!.y + a!.height <= b!.y || b!.y + b!.height <= a!.y).toBe(true);
      for (const card of [firstCard, secondCard]) {
        const result = await card.evaluate(el => {
          const card = el.getBoundingClientRect(); const board = el.closest('.board')!.getBoundingClientRect();
          const title = el.querySelector('h3')!.getBoundingClientRect(); const status = el.querySelector('[aria-label="Latest input delivery"]')!.getBoundingClientRect();
          return card.left >= board.left && card.right <= board.right && title.width > 0 && title.height > 0 && status.top >= card.top && status.bottom <= card.bottom;
        });
        expect(result).toBe(true);
      }
    };
    await page.setViewportSize({ width: 1100, height: 900 }); await geometry();
    await page.screenshot({ path: info.outputPath('working-desktop.png') });
    await page.setViewportSize({ width: 390, height: 600 }); await geometry();
    await firstCard.getByRole('button', { name: /^Open conversation:/ }).click();
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await expect(pane.getByLabel('Latest input delivery')).toBeVisible();
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByLabel('Attach images', { exact: true }).setInputFiles({ name: 'observation.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') });
    await expect(page.getByRole('button', { name: 'Remove attached image' })).toBeVisible();
    await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
    const message = page.getByRole('textbox', { name: 'Message', exact: true }); await message.fill('Unconfirmed input with attachment');
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    const notice = page.getByRole('status').filter({ hasText: 'no confirmed receipt' }); await expect(notice).toBeVisible();
    await expect.poll(async () => {
      const a = await pane.boundingBox(); const n = await notice.boundingBox(); const input = await pane.getByRole('form', { name: 'Message composer' }).boundingBox(); const body = await pane.locator('.pane-body').boundingBox();
      return !!a && !!n && !!input && !!body && a.height > 100 && n.y >= input.y && n.y + n.height <= input.y + input.height && body.height >= 30 && body.y + body.height <= input.y + 1 && Math.abs(a.y + a.height - (input.y + input.height)) <= 1 && a.y + a.height <= 600;
    }).toBe(true);
    await expect(pane.getByRole('region', { name: 'Conversation' }).getByText('First original conversation and its status', { exact: true })).toBeInViewport({ ratio: 1 });
    await message.focus(); await expect(message).toBeFocused();
    const retry = notice.getByRole('button', { name: 'Retry saved submission' });
    await expect(retry).toBeInViewport({ ratio: 1 });
    await expect(message).toBeInViewport({ ratio: 1 });
    const recovery = (await notice.boundingBox())!;
    expect(recovery.y + recovery.height).toBeLessThanOrEqual((await message.boundingBox())!.y);
    await retry.click({ trial: true });
    await page.screenshot({ path: info.outputPath('conversation-mobile-short.png') });
  } finally { await f.close(); }
});

test('long and prefix-sharing messages retain their meaningful content on the board', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const first = await f.say(page, `Start ${'alpha '.repeat(10)}CRITICAL RESTRICTION ${'omega '.repeat(15)}`);
    await f.zoom(page);
    const firstCard = page.locator(`[data-thread="${first}"]`);
    const summary = firstCard.locator('.summary'); await expect(summary).toContainText('CRITICAL RESTRICTION');
    const visibleTail = await summary.evaluate(el => { const node = el.firstChild; if (!node || !node.textContent) return false; const offset = node.textContent.indexOf('CRITICAL RESTRICTION'); if (offset < 0) return false; const range = document.createRange(); range.setStart(node, offset); range.setEnd(node, offset + 'CRITICAL RESTRICTION'.length); const r = range.getBoundingClientRect(); const box = el.getBoundingClientRect(); return r.height > 0 && r.top >= box.top && r.bottom <= box.bottom; });
    expect(visibleTail).toBe(true); await page.screenshot({ path: info.outputPath('long-message-card.png') });
    await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();
    const second = await f.say(page, 'Hello');
    await f.reply(page, 'Hello, this is a distinct new instruction');
    await f.zoom(page);
    await expect(page.locator(`[data-thread="${second}"] .summary`)).toContainText('Hello, this is a distinct new instruction');
  } finally { await f.close(); }
});

test('the pane and its controls stay reachable with eight saved attachments on a short viewport', async ({ page }, info) => {
  test.setTimeout(45000); const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const id = await f.say(page, 'Original short viewport message');
    await page.evaluate(thread => localStorage.setItem(`ac.compose.thread.${thread}`, JSON.stringify({ body: 'Saved draft', images: Array.from({ length: 8 }, (_, i) => ({ id: `fixture-${i}`, mime: 'image/png', size: 1 })) })), id);
    await page.reload(); await expect(page.getByRole('button', { name: 'Remove attached image' })).toHaveCount(8);
    await page.setViewportSize({ width: 390, height: 400 });
    await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    const body = pane.locator('.pane-body'); const dock = pane.getByRole('form', { name: 'Message composer' });
    await expect.poll(async () => {
      const p = await pane.boundingBox(); const b = await body.boundingBox(); const d = await dock.boundingBox();
      return !!p && !!b && !!d && b.height >= 30 && b.y >= p.y && b.y + b.height <= d.y + 1 && Math.abs(p.y + p.height - (d.y + d.height)) <= 1 && p.y + p.height <= 400;
    }).toBe(true);
    const inputStatus = pane.getByLabel('Latest input delivery'); await inputStatus.scrollIntoViewIfNeeded();
    const usable = await inputStatus.evaluate(el => { const r = el.getBoundingClientRect(); const hit = document.elementFromPoint(r.left + 4, r.top + r.height / 2); return r.height > 0 && !!hit && el.contains(hit); });
    expect(usable).toBe(true);
    await page.screenshot({ path: info.outputPath('eight-attachments-400.png') });
    const message = page.getByRole('textbox', { name: 'Message', exact: true }); await message.focus(); await expect(message).toBeFocused();
    const inputUsable = await message.evaluate(el => { const r = el.getBoundingClientRect(); const hit = document.elementFromPoint(r.left + 4, r.top + Math.min(10, r.height / 2)); return r.height > 0 && !!hit && (hit === el || el.contains(hit)); });
    expect(inputUsable).toBe(true); await page.screenshot({ path: info.outputPath('eight-attachments-input-focus.png') });
    await page.getByRole('button', { name: 'Close conversation' }).focus(); await expect(page.getByRole('button', { name: 'Close conversation' })).toBeFocused();
  } finally { await f.close(); }
});

test('a populated board compacts ordinary notes around saved positions without overlap', async ({ page }, info) => {
  test.setTimeout(45000); const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const first = await f.say(page, 'Saved first conversation');
    await page.getByRole('button', { name: 'Close conversation' }).click();
    for (let i = 2; i <= 8; i++) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Conversation ${i}`, session: null });
    await expect(page.locator('[data-thread]')).toHaveCount(8);
    await page.evaluate(id => localStorage.setItem('ac.board.other', JSON.stringify({ [id]: { x: 0, y: 0 } })), first);
    await page.reload(); await expect(page.getByRole('region', { name: 'Everything else zoomed in', exact: true })).toBeVisible(); await page.setViewportSize({ width: 1100, height: 900 });
    const cards = page.locator('[data-thread]'); await expect(cards).toHaveCount(8);
    await expect(page.locator(`[data-thread="${first}"]`)).toHaveAttribute('style', /left: 0px; top: 0px; height: 216px/);
    const geometry = await cards.evaluateAll(items => items.map(el => { const r=el.getBoundingClientRect(); return { x:r.x, y:r.y, right:r.right, bottom:r.bottom, height:r.height }; }));
    expect(geometry.some((a, i) => geometry.slice(i + 1).some(b => a.x < b.right && a.right > b.x && a.y < b.bottom && a.bottom > b.y))).toBe(false);
    expect(geometry.filter(item => item.height < 216).length).toBeGreaterThan(0);
    await page.screenshot({ path: info.outputPath('populated-desktop.png') });
  } finally { await f.close(); }
});

machines('gaps and clock errors never shift old measurements onto the current minute', () => {
  const { now, sample, feed } = machineBoard();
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

for (const width of [390, 1280]) machines.describe(`Machines at ${width}px`, () => {
  machines.use({
    viewport: { width, height: width === 390 ? 664 : 800 },
    isMobile: width === 390, hasTouch: width === 390, colorScheme: width === 390 ? 'dark' : 'light',
  });
  machines('same scale, three machines and one set of account limits', async ({ page, workspace }, info) => {
    const { feed, connect } = machineBoard();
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
  });

  machines('a fresh survey loses only the CLIs whose required quota expired', async ({ page, workspace }, info) => {
    const { now, feed, connect, quotaChecks, visible, agents, assignments, holdWorkspace } = machineBoard();
    await page.clock.install({ time: now });
    let serverNow = now;
    let checks = quotaChecks(now);
    const button = await connect(page, workspace, route =>
      route.fulfill({ json: feed(9, serverNow) }), () => checks.machines);
    await page.route('**/api/quotas', route => route.fulfill({ json: {
      updated_at: serverNow, accounts: [], surveys: checks.surveys,
    } }));
    await button.click();
    const codex = agents(page).getByRole('button', { name: / codex,/ });
    await expect(assignments(page)).toHaveText([/3 ready/, /3 ready/, /3 ready/]);
    await expect(codex.first()).toHaveAccessibleName(/Ready, Auto in use$/);
    await expect(codex.locator('.sample')).toHaveText([/^OK/, /^OK/, /^OK/]);
    const release = await holdWorkspace(page);
    try {
      await visible(page, false);
      serverNow += 120_000;
      await page.clock.fastForward(120_000);
      await visible(page, true);
      await expect(assignments(page)).toHaveText([/2 ready/, /2 ready/, /3 ready/]);
      await page.getByRole('button', { name: 'Agents', exact: true }).click();
      await expect(codex).toHaveText([/Expired.*Stale/, /Expired.*Stale/, /Ready.*OK/]);
      await expect(codex.first()).toHaveAccessibleName(/Expired, Auto unconfirmed$/);
      await expect(agents(page).getByRole('button', { name: / (pi|opencode), Ready,/ })).toHaveCount(6);
      await page.screenshot({ path: info.outputPath('required-quota.png') });
    } finally {
      checks = quotaChecks(serverNow);
      release();
    }
    await expect(assignments(page)).toHaveText([/3 ready/, /3 ready/, /3 ready/]);
    await expect(codex.first()).toHaveAccessibleName(/Ready, Auto in use$/);
    await page.clock.fastForward(16_000);
    await expect(codex.locator('.sample')).toHaveText([/^OK/, /^OK/, /^OK/]);
  });

  machines('the controller check stays separate from a host with invalid metrics', async ({ page, workspace }) => {
    const { connect, feed, agents } = machineBoard();
    const reason = 'slots_full (at 2026-12-01 01:02:03 UTC)';
    const button = await connect(page, workspace, route => {
      const snapshot = feed();
      const activity = { working: 2, waiting: 0, idle: 0, unknown: 0, other: 0 };
      const invalid = { ...snapshot.hosts[0]!.metrics!, samples: snapshot.hosts[0]!.metrics!.samples.toReversed() };
      Object.assign(snapshot.hosts[0]!, { activity, metrics: invalid });
      return route.fulfill({ json: snapshot });
    }, undefined, reason);
    await button.click();
    const local = page.locator('[data-resource="desk"]');
    await expect(local).toContainText('Metrics unavailable');
    await expect(local).toContainText('2 working');
    await expect(local).not.toContainText('No response');
    const check = agents(page).getByText('Last automatic start check', { exact: true });
    await expect(agents(page)).not.toContainText(reason);
    await check.click();
    await expect(agents(page).getByText(reason)).toBeVisible();
    await expect(local).not.toContainText(reason);
    await check.click();
    await expect(agents(page)).not.toContainText(reason);
  });

  machines('an unsurveyed peer leaves the roster and stops receiving requests', async ({ page, workspace }) => {
    const { now, names, survey, feed, connect, agents } = machineBoard();
    const hosts = survey(now);
    const peer = hosts[2]!;
    Object.assign(peer, { checked_at: null, fresh: false, agents: [] });
    let roster = names, requests = 0;
    await page.clock.install({ time: now });
    await page.route('**/api/reach?host=' + peer.host, route => {
      ++requests;
      return route.fulfill({ json: { hosts: [{ name: peer.host, reached: true, panes: [] }] } });
    });
    const button = await connect(page, workspace, route =>
      route.fulfill({ json: feed(9, now, roster) }), () => hosts);
    await button.click();
    const heading = agents(page).locator(`[data-machine="${peer.host}"]`);
    const detail = agents(page).getByRole('region', { name: 'Machine details' });
    await heading.click();
    await expect(detail).toContainText('Overlord lists this machine');
    await expect.poll(() => requests).toBe(1);
    roster = [names[0]!, names[1]!, 'new-peer'];
    await page.clock.fastForward(16_000);
    await expect(heading).toContainText('Unavailable');
    await expect(detail).toContainText('No longer in the current machine list');
    await heading.click();
    await heading.click();
    await page.clock.fastForward(31_000);
    await expect(detail).not.toContainText('Overlord lists this machine');
    await expect(detail.getByLabel('Sessions ac cannot reach')).toHaveCount(0);
    expect(requests).toBe(1);
  });
});

machines('resource polling discards late reads, refreshes disk independently and stops on close', async ({ page, workspace }) => {
  const { feed, connect, visible } = machineBoard();
  await page.clock.install();
  let calls = 0;
  const held = Promise.withResolvers<void>();
  const button = await connect(page, workspace, async route => {
    const count = ++calls;
    if (count === 2) await held.promise;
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
  held.resolve();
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

machines('Agents distinguishes nine ready CLIs from six measured allowances through delays and failures', async ({ page, workspace }) => {
  const { feed, survey, connect, allowances, checkEvidence, visible } = machineBoard();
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

machines('Agents stays selected when the last two sections share the end of the dialog', async ({ page, workspace }) => {
  const { feed, survey, connect, allowances, agents, inventory, assignments } = machineBoard();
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

machines('a delayed workspace cannot keep 19-minute surveys ready after two minutes away', async ({ page, workspace }) => {
  const { names, feed, survey, connect, allowances, visible, agents, inventory, assignments, checkEvidence, holdWorkspace } = machineBoard();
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

  const release = await holdWorkspace(page);
  try {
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
    release();
  }
  await expect(assignments(page)).toHaveText(names.map(() => /3 ready/));
  await page.clock.fastForward(16_000);
  await expect(positive).toHaveCount(6);
  await checkEvidence(page, 'new board and matching allowances', 'OK');
});

machines('a roster change invalidates a departed host even while its survey and work are recent', async ({ page, workspace }) => {
  const { names, feed, survey, connect, allowances, agents, inventory, assignments, checkEvidence } = machineBoard();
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

machines('a phone shows the tightest account window beside separate machine readings without a hover', async ({ browser, workspace }, info) => {
  const { clis, feed, survey, connect, allowances, agents, checkEvidence } = machineBoard();
  const page = await browser.newPage({ viewport: { width: 390, height: 664 }, isMobile: true, hasTouch: true });
  try {
    const checked = Date.now();
    const button = await connect(page, workspace, route => route.fulfill({ json: feed(9, checked) }), () => survey(checked));
    const accounts = clis.map((cli, i) => ({
      id: 'sample-' + i, provider: cli === 'agy' ? 'google' : cli, cli, number: i + 1,
      current: true, updated_at: checked - 2 * 60_000, source: i === 1 ? 'Shared' : 'Local',
      windows: [
        { label: '5h', remaining: 90.7, resets_at: Math.floor(checked / 1000) + 3600 },
        { label: '7d', remaining: i === 2 ? 0.7 : 14 + i + 0.363575, resets_at: Math.floor(checked / 1000) + 125 * 3600 },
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
      for (const text of ['7d', (i === 2 ? '<1' : String(14 + i)) + '% left', 'Reset in 5d', account.source, '2m ago']) {
        await expect(summary).toContainText(text);
      }
      await expect(summary).not.toContainText('90%');
      await expect(summary).not.toContainText('.363');
      if (i === 2) await expect(summary).not.toContainText(/(?<![<\d])0% left/);
    }
    expect(await section.locator('.grid, button').evaluateAll(nodes => nodes.every(el => el.scrollWidth <= el.clientWidth))).toBe(true);
    await page.screenshot({ path: info.outputPath('quota-and-surveys.png') });
    await summaries.nth(1).tap();
    const selected = page.locator('.quota[data-agent="agy"]');
    await expect(selected).toBeFocused();
    await expect(selected).toBeInViewport({ ratio: 1 });
    await expect(selected).toContainText('90%');
    await expect(selected).toContainText('15%');
    await expect(selected.getByRole('img', { name: '90% remaining', exact: true })).toBeVisible();
    await expect(selected.getByRole('img', { name: '15% remaining', exact: true })).toBeVisible();
    await expect(selected).not.toContainText('.7');
    await summaries.nth(2).tap();
    const scarce = page.locator('.quota[data-agent="codex"]');
    await expect(scarce.getByRole('img', { name: '<1% remaining', exact: true })).toBeVisible();
    await expect(scarce.locator('.window.empty')).toHaveCount(0);
  } finally { await page.close(); }
});
