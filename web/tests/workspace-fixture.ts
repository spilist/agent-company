import { expect, type Page } from '@playwright/test';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { spawn, execFileSync, type ChildProcess } from 'node:child_process';
import { createServer } from 'node:net';
import type { Workspace } from '../src/workspace.ts';

const binary = resolve('../target/debug/ac');
const assets = resolve('dist/workspace');

export class Fixture {
  directory = '';
  store = '';
  origin = '';
  token = '';
  server: ChildProcess | null = null;
  serial = 0;
  filesConfig: string | undefined;
  commanderLogin: string | undefined;
  async start(configureFiles?: (directory: string) => Promise<unknown>) {
    this.directory = await mkdtemp(join(tmpdir(), 'ac-workspace-browser-'));
    this.store = join(this.directory, 'store');
    if (configureFiles) { this.filesConfig = join(this.directory, 'files-config.json'); await writeFile(this.filesConfig, JSON.stringify(await configureFiles(this.directory))); }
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
    this.server = spawn(binary, ['workspace', 'serve', this.store, assets, this.origin.replace('http://', ''), this.origin], { stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, AC_FILES_CONFIG: this.filesConfig, AC_COMMANDER_LOGIN: this.commanderLogin, AC_IDENTITY_PROXY_UID: String(process.getuid?.() ?? 0) } });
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
    await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toBeVisible();
  }
  async say(page: Page, body = 'Make first use work without my help.') {
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill(body);
    await page.getByRole('button', { name: 'Send message', exact: true }).click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    return this.show().comments.at(-1)!.thread;
  }
  thread(id: string) { return this.show().threads.find(t => t.id === id)!; }
  async enroll() {
    await this.apply('commander', { operation: 'commission', role: 'main', sessions: ['fixture-codex','fixture-claude'], scope: { kind: 'company' }, capabilities: ['create','work','manage','assess','publish'], source: this.show().comments[0].source, reason: 'Fixture standing responsibility; not a real provider or human acceptance.' });
    const commission = this.show().commissions[0];
    await this.apply('fixture-codex', { operation: 'bind', commission: commission.id, generation: 0, session: 'fixture-codex', reason: 'Initial enrolled owner', evidence: [{ reference: 'fixture', observation: 'Registered identity and current generation' }] });
  }
  async frame(thread: string, title = 'First use, without the friction') {
    return this.apply('fixture-codex', { operation: 'frame', thread, basis: this.thread(thread).basis, title, summary: 'Own the installation journey and keep responding to new cases.', next: 'Inspect the real caller and verify the cause.', attention: 'owner', links: [], evidence: [] });
  }
}
