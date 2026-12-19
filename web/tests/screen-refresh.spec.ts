import { createHash, randomBytes } from 'node:crypto';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { mergeScreen, type Workspace } from '../src/workspace.ts';

test('a board change at 1MB/s updates the screen without a reconnect banner or a board-sized refresh', async ({ page }) => {
  test.setTimeout(120000);
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'A slow-link conversation', session: null })).result.thread as string;
    await f.connect(page);
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await f.zoom(page);
    // Grow the board to a little over 12 MB of comments, as the live board grew past its bound.
    const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    const template = JSON.parse((db.prepare('SELECT source FROM workspace_comments ORDER BY sequence LIMIT 1').get() as { source: string }).source);
    const insert = db.prepare('INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest,report,report_commit) VALUES (?,?,?,?,?,?,?,NULL,NULL)');
    for (let n = 0; n < 190; n++) {
      const id = `slow-bulk-${n}`;
      const body = randomBytes(48 * 1024).toString('base64');
      const event = structuredClone(template);
      event.id = id; event.timestamp = '2026-12-19T11:00:00.000Z';
      event.content = [{ type: 'text', text: body }];
      event.record = { ...event.record, parent: thread, body, actor: 'commander', main: true };
      const encoded = JSON.stringify(event);
      insert.run(id, thread, 'commander', body, '2026-12-19T11:00:00.000Z', encoded, createHash('sha256').update(encoded).digest('hex'));
    }
    db.close();
    const fullStarted = Date.now();
    const fullResponse = await page.request.get(`${f.origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${f.token}`, 'AC-View': 'board', 'AC-Refresh': '0' } });
    const fullBody = await fullResponse.body();
    const fullMs = Date.now() - fullStarted;
    expect(fullMs).toBeGreaterThan(0);
    expect(fullResponse.ok()).toBe(true);
    expect(fullBody.length).toBeGreaterThan(10_000_000);
    const reads: { refresh: boolean; thread: string | undefined; bytes: number; ms: number; status: number }[] = [];
    await page.route('**/api/state', async route => {
      const response = await route.fetch();
      const body = await response.body();
      const startedAt = Date.now();
      reads.push({ refresh: route.request().headers()['ac-refresh'] === '1', thread: route.request().headers()['ac-thread'], bytes: body.length, ms: 0, status: response.status() });
      // 1 MB/s link: the delay follows the bytes the server returned.
      const ms = Math.round(body.length / (1024 * 1024) * 1000);
      if (ms > 0) await new Promise(resolve => setTimeout(resolve, ms));
      reads.at(-1)!.ms = Date.now() - startedAt;
      await route.fulfill({ response, body });
    });
    await f.apply('commander', { operation: 'comment', thread, body: 'A board change crosses the slow link' });
    await expect(page.locator('[data-thread] .summary').first()).toContainText('A board change crosses the slow link', { timeout: 20000 });
    await expect(page.locator('[data-notice="workspace-disconnected"]')).toHaveCount(0);
    await expect(page.locator('[data-notice="workspace-stale"]')).toHaveCount(0);
    const narrow = reads.filter(read => read.refresh);
    expect(narrow.length).toBeGreaterThan(0);
    const biggest = Math.max(...narrow.map(read => read.bytes));
    expect(biggest).toBeLessThan(250_000);
    expect(fullBody.length).toBeGreaterThan(biggest * 20);
    // Also open the grown conversation and let another change arrive while it is open.
    await page.locator('[data-thread] .note-content').first().click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    await f.apply('commander', { operation: 'comment', thread, body: 'A change inside the open conversation' });
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('A change inside the open conversation', { timeout: 20000 });
    await expect(page.locator('[data-notice="workspace-disconnected"]')).toHaveCount(0);
    const opened = reads.filter(read => read.refresh && read.thread === thread);
    expect(opened.length).toBeGreaterThan(0);
    expect(Math.max(...opened.map(read => read.bytes))).toBeLessThan(300_000);
  } finally {
    await page.unrouteAll({ behavior: 'wait' }).catch(() => undefined);
    await f.close();
  }
});


test('merging a preview keeps the full message and report text already held', () => {
  const long = 'x'.repeat(700);
  const before = {
    comments: [{ id: 'c', sequence: 1, thread: 't', actor: 'commander', body: long, images: [{ id: 'i' }], acknowledged_by: ['main'] }],
    journal: { tasks: [{ id: 'task', mission: 'm', reports: [{ id: 'r', summary: long, evidence: [{ reference: 'r', observation: 'kept' }] }], revisions: [], assessments: [], sorties: [] }] },
  } as unknown as Workspace;
  const after = {
    screen: true,
    comments: [{ id: 'c', sequence: 1, thread: 't', actor: 'commander', body: 'x'.repeat(512) + '…', preview: true, images: [], acknowledged_by: [] }],
    journal: { tasks: [{ id: 'task', mission: 'm', reports: [{ id: 'r', summary: 'x'.repeat(500), summary_preview: true }], revisions: [], assessments: [], sorties: [] }] },
  } as unknown as Workspace & { screen: true };
  const merged = mergeScreen(before, after);
  expect(merged.comments[0]!.body).toBe(long);
  expect(merged.comments[0]!.images).toEqual([{ id: 'i' }]);
  expect(merged.comments[0]!.acknowledged_by).toEqual([]);
  expect(merged.journal.tasks[0]!.reports[0]!.summary).toBe(long);
  expect(merged.journal.tasks[0]!.reports[0]!.evidence).toEqual([{ reference: 'r', observation: 'kept' }]);
});
