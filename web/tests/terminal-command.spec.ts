import { expect } from '@playwright/test';
import { spawn, execFileSync, type ChildProcess } from 'node:child_process';
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { createServer as createTcpServer } from 'node:net';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Fixture, workspaceTest as test } from './workspace-fixture.ts';

test.use({ workspaceSessions: ['fixture-codex'] });

test('a requested terminal command is visible and copyable on a phone', async ({ page, workspace: f }) => {
  const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Help with login', session: 'fixture-codex' })).result.thread as string;
  await f.apply('fixture-codex', { operation: 'comment', thread, body: '사령관이 터미널에서 할 일: old command' });
  const command = 'aws sso login --profile example\nprintf "done"';
  await f.apply('fixture-codex', { operation: 'comment', thread, body: `사령관이 터미널에서 할 일:\n\`\`\`sh\n${command}\n\`\`\`\nThen come back.` });
  await f.apply('commander', { operation: 'comment', thread, body: '사령관이 터미널에서 할 일: this is not an agent request' });
  await page.setViewportSize({ width: 390, height: 664 });
  await f.connect(page);
  await f.zoom(page, 'Everything else', thread);
  const pane = page.getByRole('complementary', { name: 'Selected conversation' });
  await expect(pane.locator('.command code').filter({ hasText: command })).toBeVisible();
  await page.evaluate(() => { Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: (value: string) => { (window as unknown as { copied: string }).copied = value; return Promise.resolve(); } } }); });
  await pane.getByRole('button', { name: 'Copy', exact: true }).click();
  await expect(pane.getByRole('button', { name: 'Copied' })).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as { copied: string }).copied)).toBe(command);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  const longCommand = Array.from({ length: 30 }, (_, i) => `echo line-${i}`).join('\n');
  await f.apply('fixture-codex', { operation: 'comment', thread, body: `사령관이 터미널에서 할 일:\n\`\`\`sh\n${longCommand}\n\`\`\`` });
  const preview = pane.locator('.command code').filter({ hasText: 'echo line-29' });
  await expect(preview).toBeVisible();
  expect((await preview.boundingBox())!.height).toBeLessThan(120);
  await expect(pane.getByRole('button', { name: 'Copy', exact: true })).toBeVisible();
  await page.evaluate(() => { Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: () => Promise.reject(new Error('denied')) } }); });
  await pane.getByRole('button', { name: 'Copy', exact: true }).click();
  await expect(pane.getByRole('alert')).toContainText('Copy failed');
});

test('the commander connects one terminal by hand and disconnects it on a phone', async ({ page }) => {
  const pane = (id: string, agent: string, folder: string, more = {}) => ({ pane: id, agent, state: 'working', state_approx: false, pending_questions: 0, session_id: `session-${id}`, latest_request: 'Compare the two importers and tell me which one is slower.', cwd: `/work/${folder}`, delivery: 'typed', ...more });
  const sessions = [pane('%3', 'claude', 'importer'), pane('%5', 'codex', 'board', { state_approx: true }), pane('%8', 'agy', 'notes', { delivery: 'none', latest_request: null })];
  const daemon = createServer((request, response) => { response.setHeader('content-type', 'application/json'); response.end(JSON.stringify(request.url?.startsWith('/api/peers') ? { self: 'fixture', peers: [] } : { host: 'fixture', now: 0, sessions })); });
  await new Promise<void>(done => daemon.listen(0, '127.0.0.1', done));
  const f = new Fixture();
  f.overlord = { base: `http://127.0.0.1:${(daemon.address() as AddressInfo).port}`, page: 'https://overlord.test' };
  try {
    await f.start(['fixture-codex']);
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Compare the importers', session: null })).result.thread as string;
    await page.setViewportSize({ width: 390, height: 844 });
    await f.connect(page);
    await f.zoom(page, 'Everything else', thread);
    const selected = page.getByRole('complementary', { name: 'Selected conversation' });
    const fits = async () => expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    await selected.getByText('Connect a terminal you opened').click();
    await expect(selected.getByText('copied into this conversation')).toBeVisible();
    await expect(selected.getByText('Cannot connect: codex does not say for certain')).toBeVisible();
    await expect(selected.getByRole('button', { name: /^Connect / })).toHaveCount(1);
    await fits();
    expect((await f.thread(thread)).session, 'reading the list connects nothing').toBeNull();
    await selected.getByRole('button', { name: 'Connect claude in importer %3' }).click();
    await expect(selected.getByText('Connected to your terminal: claude in importer')).toBeVisible();
    expect((await f.thread(thread)).connected).toBe(true);
    await fits();
    await selected.getByRole('button', { name: 'Disconnect' }).click();
    const listed = page.waitForResponse(r => r.request().method() === 'GET' && r.url().includes('/api/connect?thread='));
    await selected.getByText('Connect a terminal you opened').click();
    const second = await listed;
    expect(second.status()).toBe(200);
    expect((await second.json()).panes[0].provider_session).toBe('session-%3');
    await expect(selected.getByRole('button', { name: 'Connect claude in importer %3' })).toBeVisible();
    expect((await f.thread(thread)).connected).toBeUndefined();
    sessions[0].session_id = 'another-session';
    const refused = page.waitForResponse(r => r.request().method() === 'POST' && r.url().endsWith('/api/connect') && r.status() === 409);
    await selected.getByRole('button', { name: 'Connect claude in importer %3' }).click();
    expect(await (await refused).json()).toEqual({ error: 'That window no longer runs the session you chose.' });
    await expect(selected.getByRole('alert')).toContainText('no longer runs the session you chose');
    await expect(selected.getByText('Connected to your terminal')).toHaveCount(0);
    expect((await f.thread(thread)).connected).toBeUndefined();
  } finally { await f.close(); daemon.close(); }
});

const overlordBin = resolve('../vendor/overlord/target/debug/overlord');

async function freePort() {
  const socket = createTcpServer();
  await new Promise<void>(done => socket.listen(0, '127.0.0.1', done));
  const address = socket.address();
  if (!address || typeof address === 'string') throw new Error('No free port');
  await new Promise<void>((done, reject) => socket.close(error => error ? reject(error) : done()));
  return address.port;
}

async function waitFor(url: string, child: ChildProcess, log: () => string) {
  const until = Date.now() + 15000;
  while (Date.now() < until) {
    if (child.exitCode !== null) throw new Error(`Overlord exited ${child.exitCode}: ${log()}`);
    try {
      const response = await fetch(url, { headers: { 'X-Overlord': 'ac' } });
      if (response.ok) return;
    } catch {}
    await new Promise(done => setTimeout(done, 100));
  }
  throw new Error(`Overlord did not answer: ${log()}`);
}

function stateTree(root: string, prefix = ''): Record<string, string> {
  const out: Record<string, string> = {};
  for (const entry of readdirSync(join(root, prefix), { withFileTypes: true })) {
    const name = prefix ? `${prefix}/${entry.name}` : entry.name;
    if (name === 'metrics.jsonl') continue;
    if (entry.isDirectory()) Object.assign(out, stateTree(root, name));
    else out[name] = readFileSync(join(root, name)).toString('base64');
  }
  return out;
}

test('a real Overlord pane is opened from the Terminals UI, shows output and receives a key', async ({ page }) => {
  test.setTimeout(120000);
  if (!existsSync(overlordBin)) {
    throw new Error(`Build the real Overlord daemon first: ${overlordBin} is missing`);
  }
  const temp = mkdtempSync(join(tmpdir(), 'ac-real-terminal-'));
  const tmuxDir = join(temp, 'tmux');
  const stateDir = join(temp, 'state');
  const configDir = join(temp, 'overlord-config');
  const binDir = join(temp, 'bin');
  for (const dir of [tmuxDir, stateDir, configDir, binDir]) mkdirSync(dir, { recursive: true });
  const tmuxBin = join(binDir, 'tmux');
  const systemTmux = ['/usr/bin/tmux', '/opt/homebrew/bin/tmux', '/usr/local/bin/tmux'].find(existsSync);
  if (!systemTmux) throw new Error('tmux is required for the real terminal test');
  copyFileSync(systemTmux, tmuxBin);
  chmodSync(tmuxBin, 0o755);
  const env: Record<string, string | undefined> = {
    ...process.env,
    HOME: temp,
    PATH: `${binDir}:${process.env.PATH ?? ''}`,
    TMUX_TMPDIR: tmuxDir,
    OVERLORD_CONFIG_DIR: configDir,
    OVERLORD_SOCK: join(stateDir, 'hook.sock'),
    OVERLORD_TMUX: tmuxBin,
  };
  delete env.TMUX;
  delete env.TMUX_PANE;
  execFileSync(tmuxBin, ['new-session', '-d', '-s', 'work', '-x', '120', '-y', '40'], { env });
  execFileSync(tmuxBin, ['set-option', '-g', 'default-shell', '/bin/sh'], { env });
  execFileSync(tmuxBin, ['set-option', '-g', 'default-command', '/bin/sh'], { env });
  const port = await freePort();
  const overlordPage = `http://127.0.0.1:${port}`;
  let output = '';
  let daemon: ChildProcess | undefined;
  const f = new Fixture();
  try {
    f.overlord = { base: overlordPage, page: overlordPage };
    await f.start();
    daemon = spawn(overlordBin, [
      'daemon',
      '--listen',
      `127.0.0.1:${port}`,
      '--name',
      'local',
      '--peer',
      `local=${overlordPage}`,
    ], {
      env: {
        ...env,
        OVERLORD_BOARD: `${f.origin}/agent-company/`,
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    daemon.stdout?.on('data', chunk => { output += chunk; });
    daemon.stderr?.on('data', chunk => { output += chunk; });
    await waitFor(`${overlordPage}/api/peers`, daemon, () => output);

    const snapshot = () => ({ state: stateTree(stateDir), config: stateTree(configDir) });
    await expect.poll(() => {
      const names = readdirSync(stateDir);
      return names.includes('quotas.json') && names.includes('vapid.json');
    }).toBe(true);
    const before = snapshot();
    const readOnly = await fetch(`${overlordPage}/api/sessions?read_only=1`, {
      headers: { 'X-Overlord': 'ac' },
    });
    expect(readOnly.status).toBe(200);
    expect((await readOnly.json()).read_only).toBe(true);
    expect(snapshot()).toEqual(before);

    const created = await fetch(`${overlordPage}/api/terminal-create`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'X-Overlord': 'ac',
      },
      body: JSON.stringify({
        request_id: 'real-terminal-open-1',
        kind: 'window',
        target: null,
        cwd: temp,
      }),
    });
    const createdText = await created.text();
    expect(created.status, createdText).toBe(200);
    const target = JSON.parse(createdText);
    expect(target.pane).toMatch(/^%\d+$/);

    await f.connect(page);
    await page.setViewportSize({ width: 1280, height: 844 });
    await page.getByRole('button', { name: 'Terminals', exact: true }).click();
    const list = page.getByLabel('Overlord terminals');
    await expect(list).toBeVisible();
    await list.locator(`[data-tree-id="local|${target.pane}"]`).click();
    const frame = page.frameLocator('.terminal-panel iframe');
    await expect(page.locator('.terminal-panel iframe')).toHaveAttribute(
      'src',
      `${overlordPage}/embed/t/local/${target.pane.slice(1)}`,
    );
    await expect(page.getByRole('region', { name: 'Terminal', exact: true }).getByRole('heading')).toContainText('local');
    await frame.getByLabel('Terminal input').click();
    const nonce = `${Date.now()}`;
    const outputMarker = `real-pane-output-${nonce}`;
    const inputMarker = `key-arrived-${nonce}`;
    const canary = join(temp, 'arrived');
    const canvas = frame.locator('#term canvas');
    await expect(canvas).toBeVisible();
    const color = [17, 113, 83];
    const rendered = () => canvas.evaluate((element: HTMLCanvasElement, [red, green, blue]) => {
      const pixels = element.getContext('2d')!.getImageData(0, 0, element.width, element.height).data;
      for (let i = 0; i < pixels.length; i += 4) {
        if (pixels[i] === red && pixels[i + 1] === green && pixels[i + 2] === blue && pixels[i + 3] === 255) return true;
      }
      return false;
    }, color);
    await page.keyboard.type(
      `printf '\\033[48;2;${color.join(';')}mreal-pane-'; printf 'output-${nonce}\\033[0m\\n'; printf '${inputMarker}' > '${canary}'`,
    );
    expect(await rendered()).toBe(false);
    await page.keyboard.press('Enter');
    await expect.poll(() => existsSync(canary) && readFileSync(canary, 'utf8')).toBe(inputMarker);
    const screenUrl = `${overlordPage}/api/screen?pane=${encodeURIComponent(target.pane)}&lines=2000`;
    await expect.poll(async () => {
      const response = await fetch(screenUrl, { headers: { 'X-Overlord': 'ac' } });
      if (!response.ok) return false;
      const body = await response.json();
      return body.text.includes(outputMarker);
    }).toBe(true);
    await expect.poll(rendered).toBe(true);
    await expect(frame.locator('#term')).toHaveCSS('opacity', '1');
  } finally {
    if (f.directory) await f.close();
    if (daemon && daemon.exitCode === null) {
      daemon.kill('SIGTERM');
      await new Promise(done => {
        const timer = setTimeout(done, 5000);
        daemon!.once('close', () => { clearTimeout(timer); done(undefined); });
      });
    }
    try {
      execFileSync(tmuxBin, ['kill-server'], { env, stdio: 'ignore' });
    } catch {}
    rmSync(temp, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
  }
});
