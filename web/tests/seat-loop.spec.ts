import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shot } from './comment-fixture.ts';
import { expect, test, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

async function seatForm(page: Page) {
  return page.locator('form', { has: page.getByRole('button', { name: 'Save seat loop' }) });
}

async function openSettings(page: Page) {
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Seat loop' })).toBeVisible();
}

function seatHead(page: Page) {
  return page.locator('h3', { hasText: 'Seat loop' }).locator('xpath=following-sibling::p[1]');
}

test('commander turns the seat loop on with a skip list, then off again', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.connect(page);
    await openSettings(page);
    const form = await seatForm(page);
    // Initially off (nothing stored means off).
    await expect(seatHead(page)).toContainText(/^Off/);
    await form.getByLabel('On', { exact: true }).check();
    await form.getByLabel('Skip CLIs (comma separated)').fill('muse');
    await form.getByLabel('Reason').fill('Browser fixture');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 1 });
    // Off again, against the version just written.
    await form.getByLabel('On', { exact: true }).uncheck();
    await form.getByLabel('Skip CLIs (comma separated)').fill('');
    await form.getByLabel('Reason').fill('Browser fixture off');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/^Off/);
    const off = fixture.show();
    expect(off.seat).toMatchObject({ enabled: false, version: 2 });
  } finally {
    await fixture.close();
  }
});


test('another writer updates the open form and the save applies on top of it', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.connect(page);
    await openSettings(page);
    // The writer updates behind the form's back before the edit.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From elsewhere', expected: 0 });
    await expect(seatHead(page)).toContainText(/On, skipping muse/, { timeout: 15000 });
    const form = await seatForm(page);
    await expect(form.getByLabel('On', { exact: true })).toBeChecked();
    await form.getByLabel('Reason').fill('On top of latest');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 2 });
  } finally {
    await fixture.close();
  }
});

test('an idle tab loaded while On keeps Off after editing only the skip list', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: [], reason: 'On first', expected: 0 });
    await fixture.connect(page);
    await openSettings(page);
    await expect(seatHead(page)).toContainText(/^On/);
    // Another device turns it off; this tab receives the new state.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: false, skip: [], reason: 'Off from phone', expected: 1 });
    await expect(seatHead(page)).toContainText(/^Off/, { timeout: 15000 });
    const form = await seatForm(page);
    await expect(form.getByLabel('On', { exact: true })).not.toBeChecked();
    await form.getByLabel('Skip CLIs (comma separated)').fill('muse');
    await form.getByLabel('Reason').fill('Only wanted to skip muse');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/^Off, skipping muse/);
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: false, skip: ['muse'], version: 3 });
  } finally {
    await fixture.close();
  }
});

test('an edit started before another writer saves is refused and keeps the other change', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: [], reason: 'On first', expected: 0 });
    await fixture.connect(page);
    await openSettings(page);
    await expect(seatHead(page)).toContainText(/^On/);
    const form = await seatForm(page);
    // This tab starts editing: On turns dirty at version 1.
    await form.getByLabel('On', { exact: true }).uncheck();
    await form.getByLabel('Reason').fill('Turn it off from here');
    // Another device saves On with a skip while this tab is dirty.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From phone', expected: 1 });
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    // The save with the stale revision is refused; the other change stands.
    await expect(seatHead(page)).toContainText(/On, skipping muse/, { timeout: 15000 });
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 2 });
  } finally {
    await fixture.close();
  }
});

for (const width of [390, 1280]) {
  test(`machine evidence stays with its CLI at ${width}px`, async ({ browser }, info) => {
    const page = await browser.newPage({ viewport: { width, height: 844 }, hasTouch: width === 390, isMobile: width === 390 });
    const f = new Fixture();
    try {
      await f.start();
      const write = (name: string, record: unknown) => writeFileSync(join(f.store, name), JSON.stringify(record));
      const checked_at = Date.now();
      const codex = { profile: 'recognized', observer: true, configured: true, quota: { positive: true, updated_at: checked_at, reset_at: null } };
      const opencode = { profile: 'go_login', observer: false, configured: false, quota: null };
      write('worker-local.json', [{ host: 'controller', checked_at, agents: { codex } }, ['laptop', 'offline']]);
      const laptop = { host: 'laptop', checked_at, agents: { codex, opencode } };
      write('worker-peers.json', { laptop });
      await f.connect(page);
      await f.say(page);
      await f.enroll();
      const session = 'fixture-codex';
      const task = (await f.apply(session, { operation: 'open', title: 'Check the install guide', body: 'Read it.', requirements: 'Check prerequisites.', session, consumer: 'commander' })).result.object;
      const basis = () => f.thread(task).basis.task!.expected;
      const take = await f.apply(session, { operation: 'take', task, expected: basis() });
      await f.apply(session, { operation: 'report', task, expected: basis(), sortie: take.result.key, summary: 'Checked.', evidence: [{ reference: 'guide', observation: 'Reviewed.' }] });
      const run = { session, host: 'laptop', agent: 'codex', task, test: true };
      write('worker-runs.json', [run]);
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
      await openSettings(page);
      await page.getByText('Machines and CLIs', { exact: true }).click();
      const peer = page.getByRole('region', { name: 'laptop' });
      const code = peer.getByRole('group', { name: 'codex', exact: true });
      const other = peer.getByRole('group', { name: 'opencode', exact: true });
      await expect(code).toContainText('Test · No seat-loop record', { timeout: 15000 });
      await expect(code).toContainText('No verified report');
      await expect(other).toContainText('OpenCode Go login found. Daemon cannot read its usage. Use manual pickup.');
      await expect(other).not.toContainText('Fit');
      await expect(other).toContainText('Pickup · Off');
      await expect(other).not.toContainText('Check the install guide');
      await expect(page.getByRole('region', { name: 'controller' })).not.toContainText('Check the install guide');
      await expect(page.getByRole('region', { name: 'offline' })).toContainText('No check recorded');
      write('worker-runs.json', [{ ...run, test: false }]);
      await expect(code).toContainText('Last report · No seat-loop record', { timeout: 15000 });
      await expect(code).toContainText('Pickup · Off');
      await peer.evaluate(el => el.scrollIntoView({ block: 'start' }));
      expect(await peer.evaluate(el => el.scrollWidth <= el.clientWidth && el.getBoundingClientRect().right <= innerWidth)).toBe(true);
      await shot(page, info, `machines-${width}`);
      const expires = Date.now() + 7000;
      write('worker-peers.json', { laptop: { ...laptop, checked_at: expires - 1_200_000, agents: laptop.agents } });
      await expect(code).toContainText('Fit');
      // With the exact same file and journal, the open board must age out.
      await expect(peer).toContainText('Stale', { timeout: 15000 });
      await expect(code).toContainText('Recognition unknown');
      await expect(other).toContainText('Recognition unknown');
      await expect(other).not.toContainText('Go login');
      await expect(code).not.toContainText('Fit');
      write('worker-runs.json', [{ ...run, host: 'controller', test: false }]);
      const local = page.getByRole('region', { name: 'controller' });
      await expect(local).toContainText('Last report · Origin unknown', { timeout: 15000 });
      await expect(code).not.toContainText('Check the install guide');
      await local.getByRole('button', { name: 'Check the install guide' }).click();
      await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toBeVisible();
    } finally { await f.close(); await page.close(); }
  });
}
