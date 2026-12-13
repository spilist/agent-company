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
    test.setTimeout(60000);
    const page = await browser.newPage({ viewport: { width, height: 844 }, hasTouch: width === 390, isMobile: width === 390 });
    const f = new Fixture();
    try {
      await f.start();
      const write = (name: string, record: unknown) => writeFileSync(join(f.store, name), JSON.stringify(record));
      const checked_at = Date.now();
      const codex = { profile: 'recognized', observer: true, configured: true, quota: { positive: true, updated_at: checked_at, reset_at: null } };
      const missing = { profile: 'missing', observer: false, configured: false, quota: null };
      const claude = { ...codex, quota: { ...codex.quota, positive: false } };
      const opencode = { ...codex, quota: null };
      write('worker-local.json', [{ host: 'local', checked_at, agents: { codex, claude, muse: codex, agy: missing } }, ['laptop', 'server']]);
      const laptop = { host: 'laptop', checked_at, agents: { codex, opencode } };
      const server = { host: 'server', checked_at, agents: { codex, opencode: missing } };
      write('worker-peers.json', { laptop, server });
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
      await page.goto(`${f.origin}/agent-company/`);
      const toggle = page.getByRole('button', { name: 'Machines', exact: true });
      const table = page.getByRole('table', { name: 'Machines and CLIs' });
      await expect(table).toBeHidden();
      await expect(page.getByRole('button', { name: 'Tokens' })).toHaveCount(0);
      await expect(toggle).toBeInViewport();
      await toggle.click();
      const cell = (name: string) => table.getByRole('button', { name: new RegExp('^' + name + ',') });
      const code = cell('laptop Codex');
      const other = cell('laptop OpenCode');
      const local = cell('local Codex');
      const detail = page.getByRole('region', { name: 'CLI details' });
      await expect(code).toHaveAccessibleName(/Ready, Test only/, { timeout: 15000 });
      await expect(code.locator('time')).toHaveCount(0);
      await expect(table.getByRole('columnheader').first()).toHaveText('Auto off');
      await expect(other).toHaveAccessibleName(/No usage data/);
      await expect(other).toHaveText('?');
      await expect(cell('server Codex').getByRole('img', { name: 'Ready' })).toBeVisible();
      await expect(cell('server OpenCode')).toHaveAccessibleName(/Missing/);
      await expect(cell('server OpenCode')).toHaveText('–');
      await expect(cell('local Claude').getByRole('img', { name: 'At limit' })).toBeVisible();
      await expect(table.getByRole('row', { name: /agy/i })).toHaveCount(0);
      await expect(table.getByRole('row', { name: /^OpenCode/ }).locator('td').first()).toBeEmpty();
      const mark = table.locator('th .agent-chip.go .mark');
      await expect(mark).toBeVisible();
      await mark.evaluate(async el => {
        const mask = getComputedStyle(el).maskImage;
        const image = new Image();
        image.src = mask.slice(5, -2);
        await image.decode();
      });
      await table.getByRole('columnheader').getByRole('button', { name: /^local / }).click();
      await expect(page.getByRole('region', { name: 'Machine details' })).toContainText('Missing from PATH · agy');
      await code.click();
      await expect(detail.locator('summary')).toHaveText('laptop · Codex Ready');
      await detail.locator('summary').click();
      await expect(detail.getByText(/Test ·/)).toBeVisible();
      await expect(detail).toContainText('Check the install guide');
      await code.click();
      const refreshed = { ...laptop, agents: { codex, opencode: { ...opencode, quota: codex.quota } } };
      write('worker-peers.json', { laptop: refreshed, server });
      write('worker-runs.json', [{ ...run, test: false }]);
      const reported = f.show().journal.tasks.find(t => t.id === task)!.reports.at(-1)!.recorded_at;
      await expect(code.locator('time')).toHaveAttribute('datetime', reported, { timeout: 15000 });
      await expect(code.locator('time')).toBeInViewport();
      await expect(code.locator('time')).toHaveText(/\d+\/\d+/);
      await expect(code).not.toHaveAccessibleName(/Test only/);
      await expect(other).toHaveAccessibleName(/Ready/);
      await expect(table.locator('time')).toHaveCount(1);
      expect(await table.evaluate(el => el.getBoundingClientRect().right <= innerWidth && el.parentElement!.scrollWidth <= el.parentElement!.clientWidth)).toBe(true);
      await page.mouse.move(0, 0);
      await shot(page, info, `machines-${width}`);
      // No starter executable or history for agy anywhere. Only this peer's
      // current daemon failure can make its row visible, even with Auto off.
      const failure = { ...missing, missing_cli_at: Date.now() - 1_193_000 };
      write('worker-peers.json', { laptop: { ...refreshed, agents: { ...refreshed.agents, agy: failure } }, server });
      const problem = cell('laptop agy');
      await expect(problem).toHaveAccessibleName(/agy, CLI not found by the service/);
      await expect(problem).toHaveText('!');
      await expect(cell('local agy')).toHaveText('–');
      const sizes = await table.locator('tbody tr').evaluateAll(rows => rows.map(row => row.getBoundingClientRect().height));
      expect(new Set(sizes).size).toBe(1);
      if (width === 390) {
        expect(await table.getByRole('button').evaluateAll(buttons => buttons.every(button => {
          const box = button.getBoundingClientRect();
          return box.width >= 44 && box.height >= 44;
        }))).toBe(true);
        await problem.tap();
      } else await problem.click();
      await expect(detail.locator('summary')).toHaveText('laptop · agy CLI not found by the service');
      await expect(detail.locator('summary')).toBeVisible();
      await expect(code).toHaveAccessibleName(/Ready/);
      await shot(page, info, `missing-cli-${width}`);
      await expect(problem).toHaveCount(0, { timeout: 15000 });
      await expect(detail).toHaveCount(0);
      write('worker-peers.json', { laptop: { ...refreshed, agents: { ...refreshed.agents, agy: { ...missing, missing_cli_at: Date.now() } } }, server });
      await expect(problem).toHaveAttribute('aria-pressed', 'false');
      await code.click();
      const expires = Date.now() + 7000;
      write('worker-peers.json', { laptop: { ...refreshed, checked_at: expires - 1_200_000 }, server });
      await expect(code).toHaveAccessibleName(/Ready/);
      // With the exact same file and journal, the open board must age out.
      await expect(code).toHaveAccessibleName(/Stale/, { timeout: 15000 });
      await expect(detail.locator('summary')).toHaveText('laptop · Codex Stale');
      await expect(code.locator('time')).toHaveAttribute('datetime', reported);
      await expect(other).toHaveCount(0);
      await expect(code).not.toHaveAccessibleName(/Ready/);
      write('worker-runs.json', [{ ...run, host: 'local', test: false }]);
      await expect(local.locator('time')).toHaveAttribute('datetime', reported, { timeout: 15000 });
      await expect(code).toHaveCount(0);
      await local.click();
      await detail.locator('summary').click();
      await expect(detail.getByText(/Last report/)).toBeVisible();
      await expect(detail).toContainText('Start unknown');
      await detail.getByRole('button', { name: 'Check the install guide' }).click();
      await expect(table).toBeHidden();
      await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toBeVisible();

      await page.goto(`${f.origin}/agent-company/design/?only=machines&capture=1`);
      await cell('laptop Codex').click();
      const summary = detail.locator('summary');
      await expect(summary).toHaveText('laptop · Codex CLI not found by the service');
      expect(await summary.evaluate(el => {
        const text = document.createRange();
        text.selectNodeContents(el);
        return text.getClientRects().length;
      })).toBe(1);
      await shot(page, info, `atlas-machines-${width}`);
      await summary.click();
      await expect(detail.getByText('Check the service PATH for codex.')).toBeVisible();
    } finally { await f.close(); await page.close(); }
  });
}
