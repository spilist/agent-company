import { DatabaseSync } from 'node:sqlite';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shot } from './comment-fixture.ts';
import { expect, test } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

for (const width of [390, 1280]) test('local usage without a quota connection at ' + width, async ({ page }, info) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 800 });
    await f.start();
    let requests = 0;
    page.on('request', r => { if (r.url().includes('/api/usage?')) requests++; });
    await f.connect(page);
    await f.say(page);
    await f.enroll();
    // An enrolled standby that never binds counts by its work grant, not as main.
    await f.apply('commander', { operation: 'grant', session: 'fixture-claude', scope: { kind: 'company' }, capabilities: ['work'], source: f.show().comments[0].source, reason: 'Fixture standby work.' });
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
    const codex = join(f.directory, 'codex');
    mkdirSync(codex, { recursive: true });
    const threads = new DatabaseSync(join(codex, 'state_5.sqlite'));
    threads.exec('CREATE TABLE threads(id, rollout_path); CREATE TABLE thread_spawn_edges(parent_thread_id, child_thread_id)');
    const path = join(codex, 'rollout.jsonl');
    threads.prepare('INSERT INTO threads VALUES (?,?)').run('test-fixture-codex', path);
    threads.close();
    const usage = { input_tokens: 100, cached_input_tokens: 60, output_tokens: 7 };
    writeFileSync(path, [
      { type: 'session_meta', payload: { id: 'test-fixture-codex', model_provider: 'openai' } },
      { type: 'turn_context', payload: { model: 'demo' } },
      { type: 'event_msg', timestamp: new Date(now).toISOString(), payload: { type: 'token_count', info: { total_token_usage: usage } } }
    ].map(v => JSON.stringify(v) + '\n').join(''));
    const session = 'fixture-codex';
    async function accept(title: string, product: string, commit: string, observation: string) {
      const task = (await f.apply(session, { operation: 'open', title, body: 'Read it.', requirements: 'Find a page.', session, consumer: 'commander' })).result.object;
      const basis = () => f.thread(task).basis.task!.expected;
      const take = await f.apply(session, { operation: 'take', task, expected: basis() });
      const evidence = [{ reference: 'ac:product:' + product, observation: 'Counterexample: No result.\nRuled out by ' + observation }];
      const reported = await f.apply(session, { operation: 'report', task, expected: basis(), sortie: take.result.key, summary: 'Checked.', commit, gate: { status: 'pass', observation: 'Tested' }, evidence: [{ reference: 'guide', observation: 'Found the page.' }] });
      const report = reported.result.key;
      await f.apply('commander', { operation: 'assess', task, expected: basis(), report, verdict: 'accept', summary: 'Result inspected.', evidence });
      return { task, report, commit, receipt: JSON.stringify(evidence[0]) };
    }
    const search = await accept('Search the guide', 'guide-search', 'a'.repeat(40), 'opening the page.');
    const bookmark = await accept('Save the page', 'bookmark', 'b'.repeat(40), 'reopening the bookmark.');
    await page.goto(f.origin + '/agent-company/');
    await page.getByRole('button', { name: 'Tokens', exact: true }).click();
    const summary = page.getByText('AC usage & weekly change', { exact: true });
    await expect(summary).toBeVisible();
    expect(requests).toBe(0);
    const response = page.waitForResponse(r => r.url().endsWith('usage?hours=24'));
    await summary.click();
    expect(await (await response).text()).not.toContain('never render');
    const panel = page.getByRole('region', { name: 'Usage breakdown' });
    await expect(panel).toContainText('143 observed tokens');
    await expect(panel).toContainText('Local AC sessions only.');
    await expect(panel).toContainText('Remote usage unobserved.');
    await expect(panel).toContainText('Cache read 300');
    await expect(panel).toContainText('Input including writes 40');
    await expect(panel).toContainText('Missing fields');
    await expect(panel).toContainText('codex · 1 source · 0 unavailable · 0 incomplete reads');
    await expect(panel).toContainText('No weekly readings');
    await panel.getByText(/2 accepted/).click();
    await expect(panel).toContainText('Tokens per change unavailable');
    const totals = panel.locator('.total');
    await expect(totals.nth(0)).toContainText('main47');
    await expect(totals.nth(1)).toContainText('worker32');
    await expect(totals.nth(2)).toContainText('subagent32');
    await expect(totals.nth(3)).toContainText('unknown32');
    await expect(panel).toContainText('Of worker 32');
    await expect(panel).toContainText('claude · anthropic / example · of worker');
    await totals.nth(0).scrollIntoViewIfNeeded();
    await shot(page, info, 'roles-' + width);
    await f.stop();
    const journal = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    journal.exec('CREATE TABLE IF NOT EXISTS landing_progress(task,report,status,review_commit,review_receipt)');
    const install = journal.prepare('INSERT INTO landing_progress(task,report,status,review_commit,review_receipt) VALUES (?,?,?,?,?)');
    for (const { task, report, commit, receipt } of [search, bookmark]) install.run(task, report, 'done', commit, receipt);
    journal.close();
    const db = new DatabaseSync(join(f.store, 'usage.sqlite3'));
    db.exec("INSERT INTO accounts VALUES (1,'codex','private')");
    const insert = db.prepare('INSERT INTO samples VALUES (?,?,?,?,?)');
    for (const [age, used] of [[90000, 48], [10000, 50]]) insert.run('codex', 'private', now - age, now + 3600000, used);
    await f.restart();
    const hour = panel.getByRole('button', { name: '1h', exact: true });
    db.exec('BEGIN IMMEDIATE');
    await hour.click();
    await expect(panel.getByText(/Refresh blocked/)).toBeInViewport();
    await expect(panel).toContainText('111 observed tokens');
    await expect(panel).toContainText('Of worker 32');
    db.exec('ROLLBACK');
    // Hold the provider read until the old request owns the usage writer.
    const provider = new DatabaseSync(join(codex, 'state_5.sqlite'));
    provider.exec('BEGIN EXCLUSIVE');
    const late = Promise.withResolvers<void>();
    await page.route('**/api/usage?hours=24', async route => {
      const response = await route.fetch();
      await late.promise;
      await route.fulfill({ response });
    });
    try {
      await panel.getByRole('button', { name: '24h', exact: true }).click();
      await expect.poll(() => {
        try { db.exec('BEGIN IMMEDIATE; ROLLBACK'); return false; }
        catch (error) { if ((error as { errcode?: number }).errcode === 5) return true; throw error; }
      }).toBe(true);
      const requested = page.waitForRequest(r => r.url().endsWith('usage?hours=1'));
      await hour.click();
      await requested;
    } finally {
      provider.close();
      db.close();
    }
    await expect(hour).toHaveAttribute('aria-pressed', 'true');
    await expect(panel).toContainText('111 observed tokens');
    late.resolve();
    await page.unrouteAll({ behavior: 'wait' });
    await expect(panel).not.toContainText('Refresh blocked');
    await expect(panel).toContainText('111 observed tokens');
    await expect(panel).toContainText('50% · +2 pp');
    await panel.getByText(/2 accepted/).click();
    await expect(panel).toContainText('56 observed tokens per verified change');
    await expect(panel.getByRole('link', { name: 'Search the guide' })).toHaveAttribute('href', new RegExp(search.task + '$'));
    await expect(panel).not.toContainText('private');
    expect(await panel.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await shot(page, info, 'usage-' + width);
    await panel.getByText('Local coverage').scrollIntoViewIfNeeded();
    await expect(panel.getByText(/50%/)).toBeInViewport();
    await shot(page, info, 'weekly-' + width);
    const key = readFileSync(join(f.store, 'credentials/fixture-claude.key'), 'utf8').trim();
    const denied = await page.request.get(f.origin + '/agent-company/api/usage?hours=24', { headers: { Authorization: 'Bearer ' + key } });
    expect(denied.status()).toBe(403);
    await panel.getByRole('link', { name: 'Search the guide' }).click();
    await expect(page.getByText('Ruled out by opening the page.', { exact: false })).toBeVisible();
  } finally { await f.close(); }
});
