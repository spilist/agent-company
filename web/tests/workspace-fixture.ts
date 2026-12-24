import type { Journal } from '../src/journal.ts';
import { test as base, expect, type Page, type Request, type Route } from '@playwright/test';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { spawn, execFileSync } from 'node:child_process';
import { createServer } from 'node:net';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { workspaceAccessKey, type Comment, type Draft, type Said, type Workspace } from '../src/workspace.ts';

const binary = resolve('../target/debug/ac');
const assets = resolve('dist/workspace');

async function freeOrigin() {
  const socket = createServer();
  await new Promise<void>(done => socket.listen(0, '127.0.0.1', done));
  const address = socket.address();
  if (!address || typeof address === 'string') throw new Error('No test port');
  await new Promise<void>((done, reject) => socket.close(error => error ? reject(error) : done()));
  return `http://127.0.0.1:${address.port}`;
}

export interface StateRead {
  view: string;
  status: number;
  bytes: number;
  startedOrder: number;
  completedOrder: number | null;
  settled: boolean;
  failed: boolean;
  /** The page gave this read up for a newer one, as when a tap overtakes a poll. */
  cancelled: boolean;
  stale: boolean;
  whole: boolean;
}

/** Every state read from request start, in start order, with what crossed the wire and when it completed. */
export function recordState(page: Page) {
  const reads: StateRead[] = [];
  const pending = new Map<Request, StateRead>();
  let order = 0;
  page.on('request', request => {
    if (!request.url().endsWith('/api/state')) return;
    const read: StateRead = { view: request.headers()['ac-view'] ?? 'full', status: 0, bytes: 0, startedOrder: ++order, completedOrder: null, settled: false, failed: false, cancelled: false, stale: false, whole: request.headers()['ac-view'] === 'board' && !request.headers()['ac-refresh'] };
    pending.set(request, read);
    reads.push(read);
  });
  page.on('response', response => {
    const read = pending.get(response.request());
    if (read) { read.status = response.status(); read.stale = response.headers()['ac-stale'] === '1'; }
  });
  page.on('requestfinished', request => {
    const read = pending.get(request);
    if (!read) return;
    pending.delete(request);
    read.completedOrder = ++order;
    void request.sizes().then(sizes => {
      read.bytes = sizes.responseBodySize + sizes.responseHeadersSize;
    }).catch(() => {
      read.failed = true;
      read.status = 0;
    }).finally(() => { read.settled = true; });
  });
  page.on('requestfailed', request => {
    const read = pending.get(request);
    if (!read) return;
    pending.delete(request);
    read.completedOrder = ++order;
    read.cancelled = request.failure()?.errorText === 'net::ERR_ABORTED';
    read.failed = !read.cancelled;
    read.status = 0;
    read.settled = true;
  });
  return reads;
}

// Install before navigation. Only the test clock advances across the timeout boundary.
export async function pauseClock(page: Page) {
  const target = Date.now();
  await page.clock.install({ time: target - 60000 });
  await page.clock.pauseAt(target);
}

// Advance the board's own interval, including its visibility check.
export const nextPoll = (page: Page) => page.clock.fastForward(3000);

// Synthetic board changes use the same refresh as the three-second poll.
export const wake = (page: Page) => page.evaluate(() => window.dispatchEvent(new Event('online')));

const fixtureSessions = { 'fixture-codex': 'codex', 'fixture-claude': 'claude' } as const;
export type FixtureSession = keyof typeof fixtureSessions;
type Resolved<T> = T extends PromiseLike<unknown> ? never : T extends object ? { [K in keyof T]: Resolved<T[K]> } : T;

export class Fixture {
  directory = '';
  store = '';
  origin = '';
  token = '';
  private stopServer: (() => Promise<void>) | null = null;
  serial = 0;
  commanderLogin: string | undefined;
  /** How long a read waits before it takes a kept, older answer; 0 always takes one that may be given. */
  viewWait = '30000';
  /** Overlord's daemon and page for the server; without them the server never reads Overlord and frames nothing. */
  overlord: { base: string; page: string } | undefined;
  async start(sessions: readonly FixtureSession[] = ['fixture-codex', 'fixture-claude']) {
    this.directory = await mkdtemp(join(tmpdir(), 'ac-workspace-browser-'));
    this.store = join(this.directory, 'store');
    try {
      mkdirSync(this.store, { recursive: true });
      writeFileSync(join(this.store, 'report-commit-fixture'), '');
      await this.restart(true);
      this.token = readFileSync(this.credential('commander'), 'utf8').trim();
      for (const session of sessions) {
        await this.apply('commander', { operation: 'register', session, engine: fixtureSessions[session], provider_session: `test-${session}`, label: session });
        execFileSync(binary, ['workspace', 'key', this.store, session]);
      }
    } catch (error) {
      await this.close();
      throw error;
    }
  }
  async restart(moving = false) {
    await this.stop();
    for (let attempt = 1; ; attempt++) {
      if (moving) this.origin = await freeOrigin();
      try { return await this.serve(); } catch (error) {
        if (attempt === 20 || !String(error).includes('Address already in use')) throw error;
        if (!moving) await new Promise(done => setTimeout(done, 250));
      }
    }
  }
  /** The file that maps each repository to its checkout on this machine: ac is this checkout, and overlord a folder with one area. */
  repositories() {
    const file = join(this.directory, 'repositories.json');
    const other = join(this.directory, 'overlord');
    mkdirSync(join(other, 'docs'), { recursive: true });
    writeFileSync(join(other, 'docs/Areas.yaml'), 'areas:\n  - id: terminals\n    name: Terminals\n');
    writeFileSync(join(other, 'docs/Panes.md'), 'The panes of every machine.\n');
    writeFileSync(file, JSON.stringify({ ac: resolve('..'), overlord: other }));
    return file;
  }
  private async serve() {
    // The worker owns the only writer from spawn, including when teardown never runs.
    const child = spawn(binary, ['workspace', 'serve', this.store, assets, this.origin.replace('http://', ''), this.origin, '--exit-on-stdin-close'], { env: { ...process.env, CLAUDE_CONFIG_DIR: join(this.directory, 'claude'), CODEX_HOME: join(this.directory, 'codex'), AC_OVERLORD: this.overlord?.base ?? '', AC_OVERLORD_PAGE: this.overlord?.page ?? '', AC_REPOSITORIES: this.repositories(), XDG_RUNTIME_DIR: this.directory, AC_VIEW_WAIT_MS: this.viewWait, AC_COMMANDER_LOGIN: this.commanderLogin, AC_IDENTITY_PROXY_UID: String(process.getuid?.() ?? 0) } });
    const closed = new Promise<void>(done => child.once('close', () => done()));
    // Closing the pipe also exercises the disconnect path on every ordinary stop.
    this.stopServer = () => { child.stdin?.end(); return closed; };
    let output = '';
    try {
      await new Promise<void>((done, reject) => {
        const timer = setTimeout(() => {
          child.kill();
          reject(new Error(`Server startup timed out: ${output}`));
        }, 10000);
        child.once('error', error => { clearTimeout(timer); reject(error); });
        child.stdout?.on('data', chunk => { output += chunk; if (output.includes('Workspace listening')) { clearTimeout(timer); done(); } });
        child.stderr?.on('data', chunk => output += chunk);
        child.once('close', code => { clearTimeout(timer); reject(new Error(`Server exited ${code}: ${output}`)); });
      });
    } catch (error) {
      await this.stop();
      throw error;
    }
  }
  async stop() {
    await this.stopServer?.();
    this.stopServer = null;
  }
  /** Release any gates first so active routes can finish using the server. */
  async closeRouted(page: Page) {
    try { await page.unrouteAll({ behavior: 'wait' }); } finally { await this.close(); }
  }
  async close() { await this.stop(); await rm(this.directory, { recursive: true, force: true }); }
  private credential(actor: string) {
    return join(this.store, actor === 'commander' ? 'commander.key' : `credentials/${actor}.key`);
  }

  async apply<T extends Record<string, unknown>>(actor: string, command: T & Resolved<T>) {
    const key = `fixture-${++this.serial}`;
    if (this.stopServer) {
      // The CLI forwards the same authorized request. Fixture setup does not
      // need a subprocess and a command file for every write.
      return this.request(actor, 'commands', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ key, command }),
      });
    }
    const path = join(this.directory, `command-${this.serial}.json`);
    await writeFile(path, JSON.stringify({ key, actor, command }));
    return JSON.parse(execFileSync(binary, ['workspace', 'admin-apply', this.store, path], { encoding: 'utf8' }));
  }
  inbox(session: string): Workspace { return JSON.parse(execFileSync(binary, ['workspace', 'inbox', this.origin + '/agent-company', join(this.store, 'commander.key'), session], { encoding: 'utf8' })); }
  look(): string { return execFileSync(binary, ['workspace', 'look', this.origin + '/agent-company', join(this.store, 'commander.key')], { encoding: 'utf8' }); }
  async state(): Promise<Workspace & { journal: Journal }> {
    return this.request('commander', 'state');
  }
  private async request(actor: string, route: string, init?: RequestInit) {
    const token = readFileSync(this.credential(actor), 'utf8').trim();
    const headers = new Headers(init?.headers);
    headers.set('Authorization', `Bearer ${token}`);
    const response = await fetch(`${this.origin}/agent-company/api/${route}`, {
      ...init, headers,
      signal: AbortSignal.timeout(30000),
    });
    if (!response.ok) throw new Error(`Fixture ${actor} ${route} failed (${response.status}): ${await response.text()}`);
    return response.json();
  }
  async documentPreview(page: Page) {
    // The checkout file endpoint requires Linux. Keep the real listing, URL and navigation on macOS.
    if (process.platform !== 'darwin') return;
    const query = new URLSearchParams({ repo: 'ac', path: 'docs/design/Workspace Visual Language.md' });
    await page.route(this.origin + '/agent-company/api/repo-file?' + query, route =>
      route.fulfill({ json: { html: '<h2>Shared edges and surfaces</h2>' } }));
  }
  async connect(page: Page) {
    await page.goto(`${this.origin}/agent-company/`);
    await page.getByLabel('Access key', { exact: true }).fill(this.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await this.whole(page);
  }
  async openAuthenticated(page: Page, path = '/agent-company/', local: Record<string, string> = {}) {
    const destination = new URL(path, this.origin);
    if (destination.origin !== this.origin) throw new Error('Workspace fixture navigation must stay on its own origin');
    const setup = this.origin + '/__workspace_fixture__';
    await page.route(setup, route => route.fulfill({ contentType: 'text/html', body: '<!doctype html>' }), { times: 1 });
    await page.goto(setup);
    await page.evaluate(({ key, token, local }) => {
      sessionStorage.setItem(key, token);
      for (const [key, value] of Object.entries(local)) localStorage.setItem(key, value);
    }, { key: workspaceAccessKey, token: this.token, local });
    await page.goto(destination.href);
  }
  /** Opens the full board; a phone at the root first shows only its decisions and boards. */
  async whole(page: Page) {
    const board = page.getByRole('region', { name: 'Everything else whiteboard', exact: true });
    const rest = page.getByRole('button', { name: 'Open goals and conversations', exact: true });
    await expect(board.or(rest)).toBeVisible();
    if (await rest.isVisible()) await rest.click();
    await expect(board).toBeVisible();
  }
  /** The new post-it input of a board. */
  async fresh(page: Page, board = 'Everything else') {
    const form = page.getByRole('form', { name: 'New post-it composer', exact: true });
    const close = page.getByRole('button', { name: 'Close conversation', exact: true });
    if (await close.isVisible()) await close.click();
    if (!await page.getByRole('region', { name: `${board} zoomed in`, exact: true }).isVisible()) await this.zoom(page, board);
    await expect(form).toBeVisible();
    return form;
  }
  async say(page: Page, body = 'Make first use work without my help.') {
    const form = await this.fresh(page);
    await form.getByRole('textbox', { name: 'New post-it', exact: true }).fill(body);
    const [receipt] = await Promise.all([
      page.waitForResponse(response => {
        if (response.url() !== this.origin + '/agent-company/api/commands' || response.request().method() !== 'POST') return false;
        const command = response.request().postDataJSON()?.command;
        return command?.operation === 'discuss' && command.body === body;
      }),
      form.getByRole('button', { name: 'Send', exact: true }).click(),
    ]);
    expect(receipt.ok()).toBe(true);
    const thread: unknown = (await receipt.json()).result?.thread;
    if (typeof thread !== 'string' || !thread) throw new Error('The sent request has no conversation in its receipt');
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    return thread;
  }
  /** Zooms into a whiteboard from level 0, and opens a conversation on it when one is named. */
  async zoom(page: Page, board = 'Everything else', thread?: string) {
    const close = page.getByRole('button', { name: 'Close conversation', exact: true });
    if (await close.isVisible()) await close.click();
    const drawn = page.getByRole('region', { name: `${board} whiteboard`, exact: true });
    if (await page.getByRole('region', { name: `${board} zoomed in`, exact: true }).isVisible()) {
      if (thread) await page.locator(`article[data-thread="${thread}"] .note-content`).click();
      return;
    }
    // A goal or an area is drawn inside its repository; the board of everything else belongs to the company.
    if (!await drawn.isVisible()) {
      const home = page.getByRole('region', { name: 'ac repository', exact: true });
      const firstView = page.getByRole('status').filter({ hasText: 'Open goals and conversations' });
      if (!await home.isVisible()) { await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click(); await expect(home.or(firstView)).toBeVisible(); }
      // A phone back at the company draws the first view again; its boards are in the menu and each opens alone.
      if (await firstView.isVisible()) {
        await page.getByRole('button', { name: 'Boards and decisions', exact: true }).click();
        await page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link').filter({ hasText: new RegExp(`(^|[^a-z])${board.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`) }).first().click();
        await expect(page.getByRole('heading', { level: 1, name: board, exact: true })).toBeVisible();
        if (thread) await page.locator(`article[data-thread="${thread}"] .note-content`).click();
        return;
      }
      await expect(home).toBeVisible();
      if (!await drawn.isVisible()) await home.getByRole('link', { name: 'ac', exact: true }).click();
    }
    await drawn.getByRole('link', { name: board, exact: true }).click();
    await expect(page.getByRole('heading', { level: 1, name: board, exact: true })).toBeVisible();
    if (thread) await page.locator(`article[data-thread="${thread}"] .note-content`).click();
  }
  /** Continues the open conversation from the input at its bottom. */
  async reply(page: Page, body: string) {
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await pane.getByRole('textbox', { name: 'Message', exact: true }).fill(body);
    await pane.getByRole('button', { name: 'Send', exact: true }).click();
    await expect.poll(async () => (await this.state()).comments.at(-1)?.body).toBe(body);
  }
  async thread(id: string) { return (await this.state()).threads.find(t => t.id === id)!; }
  /** The Recent row of the commander's latest message in a conversation, or of the message with that text. */
  async said(thread: string, text?: string) { return (await this.request('commander', 'state', { headers: { 'AC-View': 'first' } })).recent.said.find((row: Said) => row.thread === thread && (!text || row.text === text)) as Said; }
  /** Opens the latest answer as another device of the commander would, so opening it again changes nothing. */
  async opened(thread: string) { const { id, version } = (await this.said(thread)).answer!; await this.request('commander', 'answer-read', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify([id, version]) }); }
  /** A receiver's acknowledgement by hand of the text of a message as it reads now. */
  read(actor: string, comment: Comment) { return this.apply(actor, { operation: 'acknowledge', thread: comment.thread, comment: comment.id, digest: comment.amended?.digest ?? comment.source.snapshot }); }
  /** Keeps a draft as `actor` through the draft route, as another browser of that identity would. */
  async keep(actor: string, id: string, revision: number, command: Record<string, unknown>): Promise<Draft> {
    return this.request(actor, `drafts/${id}`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ revision, command }) });
  }
  /** Waits for the background receiver write that follows input owed to fixture-codex; it changes the state's ETag once. */
  async receiverRecorded() {
    await expect.poll(async () => (await this.state()).delivery.receivers.some(r => r.session === 'fixture-codex' && r.receiver === 'unconfigured')).toBe(true);
  }
  async enroll() {
    const { result: commission } = await this.apply('commander', { operation: 'commission', role: 'main', sessions: ['fixture-codex','fixture-claude'], scope: { kind: 'company' }, capabilities: ['create','work','manage','assess','publish'], source: (await this.state()).comments[0].source, reason: 'Fixture standing responsibility; not a real provider or human acceptance.' });
    await this.apply('fixture-codex', { operation: 'bind', commission: commission.id, generation: 0, session: 'fixture-codex', reason: 'Initial enrolled owner', evidence: [{ reference: 'fixture', observation: 'Registered identity and current generation' }] });
  }
  async frame(thread: string, title = 'First use, without the friction') {
    return this.apply('fixture-codex', { operation: 'frame', thread, basis: (await this.thread(thread)).basis, title, summary: 'Own the installation journey and keep responding to new cases.', next: 'Inspect the real caller and verify the cause.', attention: 'owner', links: [], evidence: [] });
  }
}

/** Each changed view needs a complete response, and an answer marked stale is one view with the read that corrects it. Polls can revalidate only that same view. */
export async function expectState(reads: StateRead[], ...views: string[]) {
  let received: string[] = [];
  await expect.poll(() => {
    received = [];
    if (!reads.every(r => r.settled)) return false;
    let before: StateRead | undefined;
    for (const read of reads) {
      if (read.cancelled) continue;
      expect(read.failed).toBe(false);
      if (read.status === 304) expect(read.view).toBe(received.at(-1));
      else {
        expect(read.status).toBe(200);
        if (!(before?.stale && before.view === read.view)) received.push(read.view);
      }
      before = read;
    }
    return received.length >= views.length;
  }).toBe(true);
  expect(received).toEqual(views);
}

export const OVERLORD = 'https://overlord.test';
export type Answer = 'ready' | 'missing' | 'wrong' | 'silent';
/** A pane as Overlord lists it, named by its host's own session and window. */
export const listed = (pane: string, target: string, agent: string) => ({ pane, target, agent, cwd: '/work/project', state: 'idle', pending_questions: 0 });

/**
 * A stand-in for Overlord's embedded terminal screen at another origin: it tells the board what it shows,
 * echoes each key it receives into its own output, and asks the board to close on its back button.
 */
export function fakeEmbed(url: string, board: string, answer: (host: string, pane: string) => Answer) {
  const [, , , host, pane] = new URL(url).pathname.split('/').map(decodeURIComponent);
  const said = answer(host, '%' + pane);
  const script = `const host=${JSON.stringify(host)}, pane=${JSON.stringify('%' + pane)}, board=${JSON.stringify(board)}, answer=${JSON.stringify(said)};
const tell = m => parent.postMessage({ overlord: 'terminal', ...m }, board);
if (answer !== 'silent') tell({ state: 'booted' });
if (answer === 'ready') tell({ state: 'ready', host, pane, target: host === 'south' ? 'south-work:1.0' : 'work:0.0', agent: host === 'south' ? 'codex' : 'claude' });
if (answer === 'wrong') tell({ state: 'ready', host: 'elsewhere', pane, target: 'other:2.0', agent: 'codex' });
if (answer === 'missing') tell({ state: 'missing', host, pane });
document.getElementById('keys').addEventListener('input', e => { document.getElementById('out').textContent += host + ' ' + pane + ' got ' + e.data + '\\n'; });
document.getElementById('back').addEventListener('click', () => tell({ state: 'back' }));`;
  return `<!doctype html><meta charset="utf-8"><title>Fake Overlord</title><p>Pane ${host} ${pane}</p><label>Keys <input id="keys" autocomplete="off"></label><pre id="out"></pre><button id="back">Back to the board</button><script>${script}</script>`;
}

/** Serves the fake embedded screen and records every address Overlord's origin was asked for, with its credential header. */
export async function serveEmbed(page: Page, board: string, answer: (host: string, pane: string) => Answer = () => 'ready') {
  const asked: { path: string; authorization: string | undefined }[] = [];
  await page.route(`${OVERLORD}/**`, (route: Route) => {
    const request = route.request();
    asked.push({ path: new URL(request.url()).pathname, authorization: request.headers()['authorization'] });
    return route.fulfill({ contentType: 'text/html', body: fakeEmbed(request.url(), board, answer) });
  });
  return asked;
}

export const workspaceTest = base.extend<{ workspace: Fixture; workspaceSessions: readonly FixtureSession[] }>({
  workspaceSessions: [[], { option: true }],
  workspace: async ({ workspaceSessions }, use) => {
    const fixture = new Fixture();
    await fixture.start(workspaceSessions);
    try { await use(fixture); } finally { await fixture.close(); }
  },
});
