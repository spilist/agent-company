import { expect, test } from '@playwright/test';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { Fixture } from './workspace-fixture.ts';
import { shot } from './comment-fixture.ts';

for (const width of [390, 1280]) test('local usage without a quota connection at ' + width, async ({ page }, info) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 800 });
    await f.start();
    const project = join(f.directory, 'claude/projects/demo');
    const sessionId = 'test-fixture-claude';
    const child = join(project, sessionId, 'subagents');
    mkdirSync(child, { recursive: true });
    const now = Date.now();
    const record = (id: string, at: number) => JSON.stringify({
      sessionId, timestamp: new Date(at).toISOString(), type: 'assistant', requestId: id,
      message: { id, model: 'example', content: 'never render', usage: {
        input_tokens: 20, cache_read_input_tokens: 300, cache_creation_input_tokens: 4, output_tokens: 8
      } }
    }) + '\n';
    writeFileSync(join(project, sessionId + '.jsonl'), record('old', now - 7200000) + record('recent', now));
    writeFileSync(join(child, 'agent-a.jsonl'), record('child', now));
    let requests = 0;
    page.on('request', r => { if (r.url().includes('/api/usage?')) requests++; });
    await f.connect(page);
    await page.getByRole('button', { name: 'Tokens', exact: true }).click();
    const summary = page.getByText('AC usage & weekly change', { exact: true });
    await expect(summary).toBeVisible();
    expect(requests).toBe(0);
    const response = page.waitForResponse(r => r.url().endsWith('usage?hours=24'));
    await summary.click();
    expect(await (await response).text()).not.toContain('never render');
    const panel = page.getByRole('region', { name: 'Usage breakdown' });
    await expect(panel).toContainText('96 observed tokens');
    await expect(panel).toContainText('Cache read 600');
    await expect(panel).toContainText('No weekly readings');
    const db = new DatabaseSync(join(f.store, 'usage.sqlite3'));
    db.exec("INSERT INTO accounts VALUES (1,'codex','private')");
    const insert = db.prepare('INSERT INTO samples VALUES (?,?,?,?,?)');
    for (const [age, used] of [[90000, 48], [10000, 50]]) insert.run('codex', 'private', now - age, now + 3600000, used);
    db.close();
    await panel.getByRole('button', { name: '1h', exact: true }).click();
    await expect(panel).toContainText('64 observed tokens');
    await expect(panel).toContainText('50% · +2 pp');
    await expect(panel).not.toContainText('private');
    expect(await panel.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await shot(page, info, 'usage-' + width);
    await panel.getByText('Local coverage').scrollIntoViewIfNeeded();
    await expect(panel.getByText(/50%/)).toBeInViewport();
    await shot(page, info, 'weekly-' + width);
    const key = readFileSync(join(f.store, 'credentials/fixture-claude.key'), 'utf8').trim();
    const denied = await page.request.get(f.origin + '/agent-company/api/usage?hours=24', { headers: { Authorization: 'Bearer ' + key } });
    expect(denied.status()).toBe(403);
  } finally { await f.close(); }
});
