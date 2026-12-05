import { DatabaseSync } from 'node:sqlite';
import { test, expect, type Page, type BrowserContext } from '@playwright/test';
import { mkdtemp, readFile, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { spawn, execFileSync, type ChildProcess } from 'node:child_process';
import { createServer } from 'node:net';
import type { Workspace } from '../src/workspace.ts';

const binary = resolve('../target/debug/ac');
const assets = resolve('dist/workspace');

class Fixture {
  directory = '';
  store = '';
  origin = '';
  token = '';
  server: ChildProcess | null = null;
  serial = 0;
  async start() {
    this.directory = await mkdtemp(join(tmpdir(), 'ac-workspace-browser-'));
    this.store = join(this.directory, 'store');
    const socket = createServer();
    await new Promise<void>(done => socket.listen(0, '127.0.0.1', done));
    const address = socket.address();
    if (!address || typeof address === 'string') throw new Error('No test port');
    this.origin = `http://127.0.0.1:${address.port}`;
    await new Promise<void>((done, reject) => socket.close(error => error ? reject(error) : done()));
    for (const [session, engine] of [['fixture-codex', 'codex'], ['fixture-claude', 'claude']]) {
      await this.apply('commander', { operation: 'register', session, engine, provider_session: `test-${session}`, label: session });
    }
    this.token = execFileSync(binary, ['workspace', 'key', this.store], { encoding: 'utf8' }).trim();
    await this.restart();
    for (const session of ['fixture-codex', 'fixture-claude']) execFileSync(binary, ['workspace', 'key', this.store, session]);
  }
  async restart() {
    this.server = spawn(binary, ['workspace', 'serve', this.store, assets, this.origin.replace('http://', ''), this.origin], { stdio: ['ignore', 'pipe', 'pipe'] });
    await new Promise<void>((done, reject) => {
      let output = '';
      const timer = setTimeout(() => reject(new Error(`Server startup timed out: ${output}`)), 10000);
      this.server!.stdout!.on('data', chunk => { output += String(chunk); if (output.includes('Workspace listening')) { clearTimeout(timer); done(); } });
      this.server!.stderr!.on('data', chunk => output += String(chunk));
      this.server!.once('exit', code => { clearTimeout(timer); reject(new Error(`Server exited ${code}: ${output}`)); });
    });
  }
  async stop() {
    if (this.server && this.server.exitCode === null) {
      const process = this.server;
      await new Promise<void>(done => { process.once('exit', () => done()); process.kill('SIGTERM'); });
    }
    this.server = null;
  }
  async close() { await this.stop(); await rm(this.directory, { recursive: true, force: true }); }
  async apply(actor: string, command: Record<string, unknown>) {
    const path = join(this.directory, `command-${++this.serial}.json`);
    await writeFile(path, JSON.stringify({ key: `fixture-${this.serial}`, ...(this.server ? {} : { actor }), command }));
    const credential = join(this.store, actor === 'commander' ? 'commander.key' : `credentials/${actor}.key`);
    const args = this.server ? ['apply', `${this.origin}/agent-company`, credential, path] : ['admin-apply', this.store, path];
    return JSON.parse(execFileSync(binary, ['workspace', ...args], { encoding: 'utf8' }));
  }
  show(): Workspace { return JSON.parse(execFileSync(binary, ['workspace', 'show', `${this.origin}/agent-company`, join(this.store, 'commander.key')], { encoding: 'utf8' })); }
  async deliver(command: Record<string, unknown>, actor = 'fixture-codex') {
    const path = join(this.directory, `delivery-${++this.serial}.json`);
    await writeFile(path, JSON.stringify({ key: `delivery-${this.serial}`, command }));
    const credential = join(this.store, actor === 'commander' ? 'commander.key' : `credentials/${actor}.key`);
    return JSON.parse(execFileSync(binary, ['workspace', 'delivery', 'apply', `${this.origin}/agent-company`, credential, path], { encoding: 'utf8' })).result;
  }
  async connect(page: Page) {
    await page.goto(`${this.origin}/agent-company/`);
    await page.getByLabel('Access key', { exact: true }).fill(this.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Submit request' })).toBeVisible();
  }
  async open(page: Page, title = 'A browser request') {
    await page.getByLabel('Title', { exact: true }).fill(title);
    await page.getByLabel('Your request', { exact: true }).fill('  Preserve <script>window.injected = true</script>\nAnd my whitespace.  ');
    await page.getByLabel('Acceptance criteria', { exact: true }).fill('Recover the exact request after restart and inspect the report.');
    await page.getByRole('combobox', { name: 'Assigned session', exact: true }).selectOption('fixture-codex');
    await page.getByRole('button', { name: 'Submit request', exact: true }).click();
    await expect(page.getByRole('article', { name: 'Selected request' }).getByRole('heading', { name: title, exact: true })).toBeVisible();
  }
  async report() {
    await this.apply('commander', { operation: 'grant', session: 'fixture-codex', scope: { kind: 'company' }, capabilities: ['work'], source: this.show().comments[0].source, reason: 'Fixture execution authority' });
    const task = this.show().journal.tasks[0];
    let expected = { mission_revision: 1, revision: task.state.revision, generation: task.state.generation };
    const receipt = await this.apply('fixture-codex', { operation: 'take', task: task.id, expected });
    expected = { ...expected, generation: receipt.result.state.generation };
    await this.apply('fixture-codex', { operation: 'report', task: task.id, expected, sortie: receipt.result.key, summary: 'The original request survived the restart.', evidence: [{ reference: 'https://example.test/evidence', observation: 'Compared the original request and recovered records.' }] });
  }
}

test('browser intake, real CLI pickup, restart, live report and commander assessment share one record', async ({ page, browser }, info) => {
  test.setTimeout(60000);
  const fixture = new Fixture();
  let observer: BrowserContext | undefined;
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await fixture.start();
    await fixture.connect(page);
    await fixture.open(page);
    const task = fixture.show().journal.tasks[0];
    await page.getByLabel('Add a comment', { exact: true }).fill('Draft preserved while the server restarts.');
    await fixture.stop();
    await expect(page.getByText('Disconnected · showing last observation')).toBeVisible({ timeout: 15000 });
    await fixture.restart();
    await expect(page.getByText(/^Updated /)).toBeVisible({ timeout: 15000 });
    await expect(page.getByLabel('Add a comment', { exact: true })).toHaveValue('Draft preserved while the server restarts.');
    await page.reload();
    await expect(page.getByLabel('Add a comment', { exact: true })).toHaveValue('Draft preserved while the server restarts.');
    await page.getByRole('button', { name: 'Post comment', exact: true }).click();
    await expect(page.getByRole('region', { name: 'Conversation', exact: true }).getByText('Draft preserved while the server restarts.', { exact: true })).toBeVisible();
    observer = await browser.newContext();
    const second = await observer.newPage();
    await second.addInitScript(token => sessionStorage.setItem('ac.workspace.access', token), fixture.token);
    await second.goto(`${fixture.origin}/agent-company/`);
    await expect(second.getByRole('region', { name: 'Conversation', exact: true }).getByText('Draft preserved while the server restarts.', { exact: true })).toBeVisible();
    await fixture.report();
    await expect(page.getByRole('button', { name: 'Review this report' })).toBeVisible({ timeout: 15000 });
    await page.getByRole('button', { name: 'Review this report' }).click();
    await page.getByLabel('What did you verify?').fill('I read the original and the report after restarting the service.');
    await page.getByRole('button', { name: 'Accept result', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Commander acceptance · commander' })).toBeVisible();
    await expect(second.getByRole('heading', { name: 'Commander acceptance · commander' })).toBeVisible({ timeout: 15000 });
    await page.getByText('Original request & provenance', { exact: true }).click();
    await expect(page.getByRole('article').locator('.original .prose')).toHaveText('  Preserve <script>window.injected = true</script>\nAnd my whitespace.  ');
    expect(await page.evaluate(() => 'injected' in window)).toBe(false);
    expect(fixture.show().journal.tasks[0].id).toBe(task.id);
    expect(fixture.show().journal.tasks[0].state.phase).toBe('accepted');
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 1000 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      await page.screenshot({ path: info.outputPath(`workspace-${width}.png`), fullPage: true });
    }
    expect(errors).toEqual([]);
  } finally { await observer?.close(); await fixture.close(); }
});

test('a lost HTTP receipt recovers after reload, while stale browser review cannot approve changed requirements', async ({ page }) => {
  test.setTimeout(45000);
  const fixture = new Fixture();
  try {
    await fixture.start(); await fixture.connect(page);
    await page.route('**/api/commands', async route => { await route.fetch(); await route.abort('failed'); }, { times: 1 });
    await page.getByLabel('Title', { exact: true }).fill('Recover a lost response');
    await page.getByLabel('Your request', { exact: true }).fill('Only one request should be stored.');
    await page.getByLabel('Acceptance criteria', { exact: true }).fill('Retry the same saved operation.');
    await page.getByRole('combobox', { name: 'Assigned session', exact: true }).selectOption('fixture-codex');
    await page.getByRole('button', { name: 'Submit request', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Retry saved submission' })).toBeVisible();
    await page.reload();
    await page.getByRole('button', { name: 'Retry saved submission' }).click();
    await expect(page.getByRole('button', { name: 'Retry saved submission' })).toHaveCount(0);
    expect(fixture.show().journal.tasks).toHaveLength(1);
    expect(fixture.show().comments).toHaveLength(1);
    await fixture.report();
    await page.getByRole('button', { name: 'Review this report' }).click();
    await page.getByLabel('What did you verify?').fill('Draft review against the old requirements.');
    const task = fixture.show().journal.tasks[0];
    await fixture.apply('commander', { operation: 'revise', task: task.id, expected: { mission_revision: 1, revision: task.state.revision, generation: task.state.generation }, title: 'Changed requirements', requirements: 'Another result is now required.', consumer: 'commander', reason: 'The commander clarified intent.' });
    await expect(page.getByText(/The task or report changed/)).toBeVisible({ timeout: 15000 });
    await expect(page.getByRole('button', { name: 'Accept result', exact: true })).toBeDisabled();
    await page.reload();
    await expect(page.getByLabel('What did you verify?')).toHaveValue('Draft review against the old requirements.');
    await expect(page.getByRole('button', { name: 'Accept result', exact: true })).toBeDisabled();
    expect(fixture.show().journal.tasks[0].state.phase).toBe('ready');
  } finally { await fixture.close(); }
});

test('HTTP authority, origin and static path boundaries reject unauthorized changes', async ({ request }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    const endpoint = `${fixture.origin}/agent-company/api`;
    expect((await request.get(`${endpoint}/state`)).status()).toBe(401);
    const authorization = `Bearer ${fixture.token}`;
    expect((await request.get(`${endpoint}/state`, { headers: { authorization } })).status()).toBe(200);
    const data = { key: 'external', command: { operation: 'register', session: 'evil', engine: 'codex', provider_session: 'x', label: 'x' } };
    expect((await request.post(`${endpoint}/commands`, { headers: { authorization, origin: 'https://foreign.test' }, data })).status()).toBe(403);
    expect((await request.post(`${endpoint}/commands`, { headers: { authorization }, data })).status()).toBe(200);
    expect((await request.post(`${endpoint}/commands`, { headers: { authorization, origin: fixture.origin }, data })).status()).toBe(200);
    expect((await request.post(`${endpoint}/commands`, { headers: { authorization, origin: fixture.origin }, data: { ...data, actor: 'controller' } })).status()).toBe(422);
    expect((await request.get(`${fixture.origin}/agent-company/commander.key`)).status()).toBe(404);
    expect((await request.get(`${fixture.origin}/agent-company/../../journal.sqlite3`)).status()).toBe(404);
    expect(fixture.show().sessions).toHaveLength(3);
    const key = await readFile(join(fixture.store, 'commander.key'), 'utf8');
    expect(key).toHaveLength(64);
  } finally { await fixture.close(); }
});


test('reviewed Markdown survives a lost response and becomes unverified after an external edit', async ({ page }, info) => {
  const fixture = new Fixture();
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await fixture.start(); await fixture.connect(page); await fixture.open(page); await fixture.report();
    await page.getByRole('button', { name: 'Review this report' }).click();
    await page.getByLabel('What did you verify?').fill('Read the recovered request and report.');
    await page.getByRole('button', { name: 'Accept result', exact: true }).click();
    await page.getByRole('button', { name: 'Draft conclusion' }).click();
    await page.getByLabel('Wiki title', { exact: true }).fill('Recovery decision');
    const markdown = 'The original request survives restart.\n\n## Reconsider when\n\nThe storage boundary changes.\n\n<script>window.wikiInjected = true</script>\n<img src="https://example.test/track" onerror="window.wikiInjected=true">\n\n[unsafe](javascript:alert(1))';
    await page.getByLabel('Conclusion in Markdown').fill(markdown);
    await page.getByLabel('Why this review scope?').fill('Routine fixture summary; boundary behavior has separate code reviews.');
    await page.reload();
    await expect(page.getByLabel('Conclusion in Markdown')).toHaveValue(markdown);
    await page.getByRole('button', { name: 'Save proposal' }).click();
    await page.getByRole('button', { name: 'Review conclusion', exact: true }).click();
    const review = page.getByRole('region', { name: 'Conclusion review' });
    await expect(review.getByRole('heading', { name: 'Reconsider when' })).toBeVisible();
    await expect(review.locator('script, img, a[href^="javascript:"]')).toHaveCount(0);
    await page.route('**/agent-company/api/commands', async route => { await route.fetch(); await route.abort('failed'); }, { times: 1 });
    await page.getByRole('button', { name: 'Publish conclusion', exact: true }).click();
    await expect.poll(() => fixture.show().wiki.publications.length).toBe(1);
    await page.reload();
    await page.getByRole('button', { name: 'Retry saved submission' }).click();
    const published = page.getByRole('article', { name: 'Published conclusion' });
    await expect(published.getByText('Current · verified', { exact: true })).toBeVisible();
    const downloadEvent = page.waitForEvent('download');
    await published.getByRole('button', { name: 'Download Markdown' }).click();
    const downloaded = await downloadEvent;
    expect(downloaded.suggestedFilename()).toBe('Recovery decision.md');
    const downloadPath = await downloaded.path();
    expect(await readFile(downloadPath!, 'utf8')).toContain(markdown);
    const view = fixture.show();
    expect(view.wiki.publications).toHaveLength(1);
    const file = join(fixture.store, view.wiki.publications[0].path);
    expect(await readFile(file, 'utf8')).toEqual(await readFile(downloadPath!, 'utf8'));
    expect(await page.evaluate(() => (window as unknown as Record<string, unknown>).wikiInjected)).toBeUndefined();
    await page.screenshot({ path: info.outputPath('wiki-1440.png'), fullPage: true });
    await page.setViewportSize({ width: 390, height: 844 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await page.screenshot({ path: info.outputPath('wiki-390.png'), fullPage: true });
    await writeFile(file, 'An external edit is not an adopted conclusion.');
    await expect(published.getByText('File different · unverified', { exact: true })).toBeVisible();
    await expect(published.getByRole('button', { name: 'Download Markdown' })).toBeDisabled();
    const status = await page.request.get(`${fixture.origin}/agent-company/api/wiki/${view.wiki.publications[0].id}`, { headers: { Authorization: `Bearer ${fixture.token}` } });
    expect(status.status()).toBe(409);
    expect(errors).toEqual([]);
  } finally { await fixture.close(); }
});

test('a new browser recovers a durable pending publication and refuses a stale conclusion review', async ({ page, browser }) => {
  const fixture = new Fixture();
  let fresh: BrowserContext | undefined;
  try {
    await fixture.start(); await fixture.connect(page); await fixture.open(page); await fixture.report();
    let task = fixture.show().journal.tasks[0];
    const expected = { mission_revision: 1, revision: task.state.revision, generation: task.state.generation };
    await fixture.apply('commander', { operation: 'assess', task: task.id, expected, report: task.latest_report, verdict: 'accept', summary: 'The original was preserved.', evidence: [{ reference: 'fixture', observation: 'Read exact source.' }] });
    const proposal = await fixture.apply('fixture-codex', { operation: 'propose', thread: task.id, basis: fixture.show().threads[0].basis, critique: { required: 0, reason: 'Routine fixture conclusion', exception: null }, title: 'Pending recovery', markdown: 'Read the original before interpreting it.' });
    const database = new DatabaseSync(join(fixture.store, 'journal.sqlite3'));
    database.exec("CREATE TRIGGER interrupt_browser_adoption BEFORE INSERT ON workspace_wiki_heads BEGIN SELECT RAISE(ABORT, 'fixture storage failure'); END;");
    const pending = { key: 'interrupted-publication', command: { operation: 'publish', thread: task.id, proposal: proposal.result.proposal, digest: proposal.result.digest } };
    const response = await page.request.post(`${fixture.origin}/agent-company/api/commands`, { headers: { Authorization: `Bearer ${fixture.token}`, Origin: fixture.origin }, data: pending });
    expect(response.status()).toBe(503);
    expect(fixture.show().wiki.publications[0].state).toBe('pending');
    database.exec('DROP TRIGGER interrupt_browser_adoption;'); database.close();
    await fixture.stop(); await fixture.restart();
    fresh = await browser.newContext();
    const recovery = await fresh.newPage();
    await recovery.goto(`${fixture.origin}/agent-company/`);
    await recovery.getByLabel('Access key', { exact: true }).fill(fixture.token);
    await recovery.getByRole('button', { name: 'Connect', exact: true }).click();
    await recovery.getByRole('button', { name: 'Recover publication' }).click();
    await expect(recovery.getByText('Current · verified', { exact: true })).toBeVisible();
    await fixture.apply('fixture-codex', { operation: 'propose', thread: task.id, basis: fixture.show().threads[0].basis, critique: { required: 0, reason: 'Routine fixture conclusion', exception: null }, title: 'A second conclusion', markdown: 'A changed interpretation.' });
    await recovery.getByRole('button', { name: 'Review conclusion', exact: true }).click();
    await fixture.apply('commander', { operation: 'revise', task: task.id, expected, title: 'Reopened work', requirements: 'New operating condition', consumer: 'commander', reason: 'New evidence changes the question.' });
    await expect(recovery.getByRole('button', { name: 'Publish conclusion', exact: true })).toBeDisabled();
    await expect(recovery.getByText('Outdated · input or evidence changed', { exact: true })).toBeVisible();
    task = fixture.show().journal.tasks[0];
    expect(task.state.phase).toBe('ready');
  } finally { await fresh?.close(); await fixture.close(); }
});

test('a delegated document discussion publishes without a task and new input visibly invalidates its coverage', async ({ page, browser }, info) => {
  const fixture = new Fixture();
  let worker: BrowserContext | undefined;
  try {
    await fixture.start(); await fixture.connect(page);
    await page.getByText('Start a conversation', { exact: true }).click();
    await page.getByLabel('Stable document identifier', { exact: true }).fill('operating-contract');
    await page.getByLabel('Document reference', { exact: true }).fill('https://github.com/spilist/agent-company/blob/6b046470558e6c2aa5d81ff2906fb54422d729e9/docs/Operating%20Coverage.md');
    await page.getByLabel('Observed version', { exact: true }).fill('fixture-reviewed-revision');
    await page.getByLabel('Quoted anchor', { exact: true }).fill('Keep the original instruction authoritative.');
    await page.getByLabel('Original message', { exact: true }).fill('  Let the fixture worker publish a conclusion from this document discussion.\nPreserve the original.  ');
    await page.reload();
    await page.getByText('Start a conversation', { exact: true }).click();
    await expect(page.getByLabel('Original message', { exact: true })).toHaveValue('  Let the fixture worker publish a conclusion from this document discussion.\nPreserve the original.  ');
    await page.getByRole('button', { name: 'Open conversation', exact: true }).click();
    await expect(page.getByRole('article', { name: 'Selected conversation' }).getByRole('heading', { name: 'operating-contract', exact: true })).toBeVisible();
    expect(fixture.show().journal.tasks).toHaveLength(0);
    await page.getByText('Delegated authority · 0 active grants', { exact: true }).click();
    const authority = page.getByRole('group').filter({ has: page.getByRole('heading', { name: 'Issue a delegation', exact: true }) });
    await authority.getByRole('combobox', { name: 'Session', exact: true }).selectOption('fixture-codex');
    await authority.getByRole('combobox', { name: 'Scope', exact: true }).selectOption('document:operating-contract');
    await authority.getByLabel('Adopt knowledge', { exact: true }).check();
    await authority.getByRole('combobox', { name: 'Preserved original instruction', exact: true }).selectOption(JSON.stringify(fixture.show().comments[0].source));
    await authority.getByLabel('How does that instruction authorize this scope?', { exact: true }).fill('It explicitly allows the fixture worker to publish this discussion.');
    await authority.getByRole('button', { name: 'Issue grant', exact: true }).click();
    await expect.poll(() => fixture.show().grants.length).toBe(1);
    worker = await browser.newContext();
    const actor = await worker.newPage();
    const credential = await readFile(join(fixture.store, 'credentials/fixture-codex.key'), 'utf8');
    await actor.addInitScript(token => sessionStorage.setItem('ac.workspace.access', token), credential);
    await actor.goto(`${fixture.origin}/agent-company/`);
    await actor.getByRole('button', { name: 'Draft conclusion', exact: true }).click();
    await actor.getByLabel('Wiki title', { exact: true }).fill('Original authority matters');
    await actor.getByLabel('Conclusion in Markdown', { exact: true }).fill('The preserved document conversation establishes the scoped publication decision. No task completion is claimed.');
    await actor.getByRole('combobox', { name: 'Independent critique', exact: true }).selectOption('2');
    await actor.getByLabel('Why this review scope?', { exact: true }).fill('Observe independent evidence and finding resolution while the adoption panel stays open.');
    await actor.getByRole('button', { name: 'Save proposal', exact: true }).click();
    await actor.getByRole('button', { name: 'Review conclusion', exact: true }).click();
    const publish = actor.getByRole('button', { name: 'Publish conclusion', exact: true });
    await expect(publish).toBeDisabled();
    await actor.reload();
    await expect(publish).toBeDisabled();
    const proposal = fixture.show().wiki.proposals[0];
    const critique = { digest: proposal.digest, basis: proposal.basis, context: 'fixture-independent-intent', lens: 'Intent', evidence: [{ reference: 'fixture:delivered-review', observation: 'Read the preserved proposal in a separate fixture context.' }], verdict: 'block', complete: true, available: true, unread: 'None within the fixture subject.', findings: [{ id: 'fixture-finding', description: 'The observation requires explicit disposition.', evidence: [{ reference: 'fixture:finding-source', observation: 'The original input identifies this obligation.' }] }] };
    const recorded = await fixture.apply('fixture-codex', { operation: 'review', thread: proposal.thread, proposal: proposal.id, review: critique });
    await fixture.apply('fixture-codex', { operation: 'review', thread: proposal.thread, proposal: proposal.id, review: { ...critique, context: 'fixture-independent-state', lens: 'State', verdict: 'pass', findings: [] } });
    const panel = actor.getByRole('region', { name: 'Conclusion review', exact: true });
    await panel.getByText('Intent · delivered block · complete · available', { exact: true }).click();
    const intentReview = panel.locator('details').filter({ has: actor.getByText('Intent · delivered block · complete · available', { exact: true }) });
    await expect(intentReview.getByText('fixture:delivered-review', { exact: true })).toBeVisible();
    await expect(panel.getByText('fixture:finding-source', { exact: true })).toBeVisible();
    await expect(publish).toBeDisabled();
    await fixture.apply('fixture-codex', { operation: 'dispose', thread: proposal.thread, review: recorded.result.review, dispositions: [{ finding: 'fixture-finding', decision: 'act_before_ship', reason: 'Resolve the fixture observation with a recorded check.', resolution: [{ reference: 'fixture:resolution', observation: 'The fixture obligation was checked.' }] }] });
    await expect(panel.getByText('Required critique recorded', { exact: false })).toBeVisible();
    await expect(panel.getByText('fixture:resolution', { exact: true })).toBeVisible();
    await expect(publish).toBeEnabled();
    const late = await fixture.apply('fixture-codex', { operation: 'review', thread: proposal.thread, proposal: proposal.id, review: { ...critique, context: 'fixture-independent-late', lens: 'Late observation' } });
    await expect(publish).toBeDisabled();
    await actor.reload();
    await expect(publish).toBeDisabled();
    await expect(panel.getByText('Late observation · delivered block · complete · available', { exact: true })).toBeVisible();
    await fixture.apply('fixture-codex', { operation: 'dispose', thread: proposal.thread, review: late.result.review, dispositions: [{ finding: 'fixture-finding', decision: 'act_before_ship', reason: 'Resolve the later observation explicitly.', resolution: [{ reference: 'fixture:late-resolution', observation: 'The later obligation was checked.' }] }] });
    await expect(publish).toBeEnabled();
    await publish.click();
    await expect(actor.getByText('Current · verified', { exact: true })).toBeVisible();
    expect(fixture.show().wiki.publications[0].publisher).toBe('fixture-codex');
    expect(fixture.show().wiki.publications[0].basis?.task).toBeNull();
    expect(fixture.show().journal.tasks).toHaveLength(0);
    await page.getByLabel('Add a comment', { exact: true }).fill('A new operating condition remains unresolved.');
    await page.getByRole('button', { name: 'Post comment', exact: true }).click();
    await expect(actor.getByText('Outdated · input or evidence changed', { exact: true })).toBeVisible();
    await expect(actor.getByText('Not covered by the current conclusion', { exact: true })).toBeVisible();
    await expect(actor.getByRole('region', { name: 'Conversation', exact: true }).getByText('A new operating condition remains unresolved.', { exact: true })).toBeVisible();
    for (const width of [1440, 390]) {
      await actor.setViewportSize({ width, height: 1000 });
      expect(await actor.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      await actor.screenshot({ path: info.outputPath(`delegated-document-${width}.png`), fullPage: true });
    }
  } finally { await worker?.close(); await fixture.close(); }
});

test('delivery observations separate pending, native submission, receipt and stale recovery on both screen sizes', async ({ page }, info) => {
  test.setTimeout(60000);
  const fixture = new Fixture();
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await fixture.start();
    await fixture.connect(page);
    await fixture.open(page, 'Read the actual input');
    const region = page.getByRole('region', { name: 'Input delivery', exact: true });
    await expect(region.getByText('1 message awaits receipt from fixture-codex.')).toBeVisible();
    await expect(region.getByText('No delivery connector has been observed for this session.')).toBeVisible();
    const poll = { operation: 'poll', provider_session: 'test-fixture-codex', availability: 'idle', detail: 'Matching loaded provider fixture.' };
    await fixture.deliver({ ...poll, availability: 'question', detail: 'The provider is waiting for an answer; input remains pending.' });
    await expect(region.getByText(/Last observed: Waiting for an answer or approval/)).toBeVisible();
    const first = (await fixture.deliver(poll)).delivery;
    await expect(region.getByText('Delivery uncertain', { exact: true })).toBeVisible();
    await expect(region.getByText(/Automatic resend is paused/)).toBeVisible();
    await fixture.deliver({ operation: 'record', delivery: first.id, outcome: { kind: 'accepted', submission: 'native-browser-fixture' } });
    await expect(region.getByText('Queued by Codex', { exact: true })).toBeVisible();
    expect(fixture.show().comments[0].acknowledged_by).toEqual([]);
    execFileSync(binary, ['workspace', 'delivery', 'read', `${fixture.origin}/agent-company`, join(fixture.store, 'credentials/fixture-codex.key'), first.id]);
    expect(fixture.show().comments[0].acknowledged_by).toEqual([]);
    await fixture.deliver({ operation: 'received', delivery: first.id, digest: first.digest });
    await expect(region.getByText('Received by session', { exact: true })).toBeVisible();
    await expect(region.getByText('No unread input is awaiting this receiver.')).toBeVisible();
    const thread = fixture.show().threads[0];
    await fixture.apply('commander', { operation: 'comment', thread: thread.id, body: 'A later message remains a separate batch.' });
    await fixture.deliver(poll);
    const task = fixture.show().journal.tasks[0];
    await fixture.apply('commander', { operation: 'assign', thread: thread.id, generation: thread.generation, expected: { mission_revision: 1, revision: task.state.revision, generation: task.state.generation }, session: 'fixture-codex', reason: 'A new assignment epoch fences the earlier delivery.' });
    await expect(region.getByText('Stale route', { exact: true })).toBeVisible();
    const third = (await fixture.deliver(poll)).delivery;
    await fixture.deliver({ operation: 'retry', delivery: third.id, non_submission: { reference: 'fixture:no-native-transport', observation: 'This fixture made no native queue call.' }, quiescence: { reference: 'fixture:completed-poll-process', observation: 'The fixture poll process exited and no native operation was started.' } }, 'commander');
    await expect(region.getByText('Retry authorized', { exact: true })).toBeVisible();
    for (const summary of await region.locator('summary').all()) await summary.click();
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 1000 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      await page.screenshot({ path: info.outputPath(`delivery-${width}.png`), fullPage: true });
    }
    expect(errors).toEqual([]);
  } finally { await fixture.close(); }
});
