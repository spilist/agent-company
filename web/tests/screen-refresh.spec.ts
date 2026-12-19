import { createHash, randomBytes } from 'node:crypto';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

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
    const reads: { refresh: boolean; bytes: number; status: number }[] = [];
    await page.route('**/api/state', async route => {
      const response = await route.fetch();
      const body = await response.body();
      reads.push({ refresh: route.request().headers()['ac-refresh'] === '1', bytes: body.length, status: response.status() });
      // 1 MB/s link: the delay follows the bytes the server returned.
      const ms = Math.round(body.length / (1024 * 1024) * 1000);
      if (ms > 0) await new Promise(resolve => setTimeout(resolve, ms));
      await route.fulfill({ response, body });
    });
    await f.apply('commander', { operation: 'comment', thread, body: 'A board change crosses the slow link' });
    await expect(page.locator('[data-thread] .summary').first()).toContainText('A board change crosses the slow link', { timeout: 20000 });
    await expect(page.locator('[data-notice="workspace-disconnected"]')).toHaveCount(0);
    await expect(page.locator('[data-notice="workspace-stale"]')).toHaveCount(0);
    const narrow = reads.filter(read => read.refresh);
    expect(narrow.length).toBeGreaterThan(0);
    expect(Math.max(...narrow.map(read => read.bytes))).toBeLessThan(250_000);
  } finally {
    await page.unrouteAll({ behavior: 'wait' }).catch(() => undefined);
    await f.close();
  }
});
