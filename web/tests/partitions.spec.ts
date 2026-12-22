import { test, expect, chromium } from '@playwright/test';
import type { Page, Request } from '@playwright/test';
import { EventEmitter } from 'node:events';
import { execFile } from 'node:child_process';
import { mkdtemp, readFile, rm, symlink } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { promisify } from 'node:util';
import { started, open, pane } from './comment-fixture.ts';
import { closeWithin, finishFailure, launchCaptureBrowser, loadState, missingRegion, observed, persistCapture, trackTransport, whole } from '../playwright.config.ts';

function transportFixture() {
  const events = new EventEmitter();
  const mainFrame = {};
  return {
    events, mainFrame,
    page: { on: events.on.bind(events), mainFrame: () => mainFrame } as unknown as Page,
  };
}

function stateRequest(frame: unknown, origin = 'http://look.test', view = 'board', resourceType = 'fetch') {
  return {
    url: () => `${origin}/agent-company/api/state`,
    method: () => 'GET',
    resourceType: () => resourceType,
    headers: () => ({ 'ac-view': view }),
    failure: () => ({ errorText: 'connection reset' }),
    isNavigationRequest: () => false,
    frame: () => frame,
  } as unknown as Request;
}

function responseTo(request: Request, status: number) {
  return { request: () => request, status: () => status };
}

test('an old navigation completion cannot clear a current failure', () => {
  const { events, page, mainFrame } = transportFixture();
  const transport = trackTransport(page, 'http://look.test');
  const old = stateRequest(mainFrame);
  events.emit('request', old);
  transport.reset();
  const current = stateRequest(mainFrame);
  events.emit('request', current);
  events.emit('requestfailed', current);
  events.emit('response', responseTo(old, 200));
  events.emit('requestfinished', old);
  expect(transport.failure()?.message).toContain('connection reset');
});

test('an older overlapping completion cannot clear a newer failure', () => {
  const { events, page, mainFrame } = transportFixture();
  const transport = trackTransport(page, 'http://look.test');
  const old = stateRequest(mainFrame);
  const current = stateRequest(mainFrame);
  events.emit('request', old);
  events.emit('request', current);
  events.emit('requestfailed', current);
  events.emit('response', responseTo(old, 200));
  events.emit('requestfinished', old);
  expect(transport.failure()?.message).toContain('connection reset');
});

test('a failure older than a successful recovery cannot resurrect transport loss', () => {
  const { events, page, mainFrame } = transportFixture();
  const transport = trackTransport(page, 'http://look.test');
  const old = stateRequest(mainFrame);
  const recovered = stateRequest(mainFrame);
  events.emit('request', old);
  events.emit('request', recovered);
  events.emit('response', responseTo(recovered, 200));
  events.emit('requestfinished', recovered);
  events.emit('requestfailed', old);
  expect(transport.failure()).toBeUndefined();
});

test('foreign origins and optional state views cannot recover transport', () => {
  const { events, page, mainFrame } = transportFixture();
  const transport = trackTransport(page, 'http://look.test');
  for (const request of [
    stateRequest(mainFrame, 'http://foreign.test'),
    stateRequest(mainFrame, 'http://look.test', 'stats'),
    stateRequest(mainFrame, 'http://look.test', 'board', 'script'),
  ]) {
    events.emit('request', request);
    events.emit('requestfailed', request);
  }
  expect(transport.failure()).toBeUndefined();
  const failed = stateRequest(mainFrame);
  const error = stateRequest(mainFrame);
  events.emit('request', failed);
  events.emit('requestfailed', failed);
  events.emit('request', error);
  events.emit('response', responseTo(error, 503));
  events.emit('requestfinished', error);
  expect(transport.failure()?.message).toContain('HTTP 503');
});

test('a completed HTTP product failure outranks an earlier transport failure', () => {
  const { events, page, mainFrame } = transportFixture();
  const transport = trackTransport(page, 'http://look.test');
  const disconnected = stateRequest(mainFrame);
  const error = stateRequest(mainFrame);
  events.emit('request', disconnected);
  events.emit('requestfailed', disconnected);
  events.emit('request', error);
  events.emit('response', responseTo(error, 503));
  events.emit('requestfinished', error);
  expect(transport.failure()?.message).toContain('HTTP 503');
  expect(transport.product()?.message).toContain('HTTP 503');
});

test('a later disconnect cannot erase a confirmed state observation', async () => {
  const { events, page, mainFrame } = transportFixture();
  const transport = trackTransport(page, 'http://look.test');
  const invalid = stateRequest(mainFrame);
  const disconnected = stateRequest(mainFrame);
  events.emit('request', invalid);
  events.emit('response', {
    request: () => invalid,
    status: () => 200,
    json: async () => { throw new SyntaxError('Unexpected end of JSON input'); },
  });
  events.emit('requestfinished', invalid);
  await Promise.resolve();
  events.emit('request', disconnected);
  events.emit('requestfailed', disconnected);
  expect(transport.failure()?.message).toContain('Malformed browser state response');
});

test('capture records the actual browser process group for timeout cleanup', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-owner-'));
  const owner = join(dir, 'browser-owner');
  const browser = await launchCaptureBrowser(owner);
  try {
    const pid = Number((await readFile(owner, 'utf8')).trim());
    expect(pid).toBeGreaterThan(1);
    expect(pid).not.toBe(process.pid);
    expect(() => process.kill(-pid, 0)).not.toThrow();
  } finally {
    await browser.close();
    await rm(dir, { recursive: true, force: true });
  }
});

test('capture owns the headless shell where full Chromium is absent', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-shell-'));
  const script = `
    import { readFile } from 'node:fs/promises';
    import { launchCaptureBrowser } from './playwright.config.ts';
    const browser = await launchCaptureBrowser(process.env.OWNER);
    process.kill(-Number(await readFile(process.env.OWNER, 'utf8')), 0);
    await browser.close();`;
  try {
    let full = chromium.executablePath();
    while (!basename(full).startsWith('chromium-')) full = dirname(full);
    const shell = join(dirname(full), basename(full).replace('chromium-', 'chromium_headless_shell-'));
    await symlink(shell, join(dir, basename(shell)));
    await promisify(execFile)(process.execPath, ['--input-type=module', '-e', script], {
      cwd: join(import.meta.dirname, '..'),
      env: { ...process.env, PLAYWRIGHT_BROWSERS_PATH: dir, OWNER: join(dir, 'browser-owner') },
    });
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('phone shows a message partition and returns to unknown after an edit', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const f = await started(page, ['첫째 둘째']);
  try {
    const message = (await f.state()).comments.find(c => c.body === '첫째 둘째')!;
    await f.apply('fixture-codex', { operation: 'partition', thread: message.thread, source: message.id, digest: message.source.snapshot, previous: null, spans: [{ start: 0, end: new TextEncoder().encode(message.body).length, kind: 'unknown', reference: null, reason: null }] });
    await page.reload();
    await open(page, '첫째 둘째');
    await expect(pane(page)).toContainText('Proposed interpretation');
    await expect(pane(page)).toContainText('첫째 둘째” · unknown');
    await f.apply('commander', { operation: 'amend', thread: message.thread, comment: message.id, body: '수정된 글' });
    await page.reload();
    const edited = pane(page).locator('article.message').filter({ hasText: '수정된 글' });
    await expect(edited).toBeVisible();
    await expect(edited).not.toContainText('Proposed interpretation');
    const missing = edited.getByText('No record shows how each part of this message was handled.');
    await expect(missing).toBeHidden();
    await edited.getByLabel('Message options').click();
    await expect(missing).toBeVisible();
  } finally { await f.close(); }
});

test('capture records a missing whiteboard as a product observation', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-observation-'));
  const marker = join(dir, 'observation');
  const context = await browser.newContext();
  const page = await context.newPage();
  page.setDefaultTimeout(50);
  try {
    await expect(whole(page, marker)).rejects.toThrow();
    expect(await readFile(marker, 'utf8')).toContain('Timeout');
  } finally {
    await context.close();
    await rm(dir, { recursive: true, force: true });
  }
});

test('a disconnected browser does not become a product observation', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-disconnect-'));
  const marker = join(dir, 'observation');
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.close();
  try {
    await expect(whole(page, marker)).rejects.toThrow(/closed/);
    await expect(readFile(marker, 'utf8')).rejects.toThrow();
  } finally {
    await context.close();
    await rm(dir, { recursive: true, force: true });
  }
});

test('a diagnostic disconnect cannot erase a confirmed missing region', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-primary-'));
  const marker = join(dir, 'observation');
  const context = await browser.newContext();
  const page = await context.newPage();
  const screen = { name: 'level0', goto: '/agent-company/', wait: 'Everything else whiteboard' };
  await context.close();
  try {
    await expect(missingRegion(page, screen, marker)).rejects.toThrow('expected region missing');
    expect(await readFile(marker, 'utf8')).toContain('expected region missing');
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test('ambiguous product controls are observations', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-ambiguous-'));
  const marker = join(dir, 'observation');
  const context = await browser.newContext();
  const page = await context.newPage();
  page.setDefaultTimeout(1000);
  await page.setContent('<button>Open goals and conversations</button><button>Open goals and conversations</button>');
  try {
    await expect(whole(page, marker)).rejects.toThrow(/strict mode violation/);
    expect(await readFile(marker, 'utf8')).toContain('strict mode violation');
  } finally {
    await context.close();
    await rm(dir, { recursive: true, force: true });
  }
});

test('browser-side state transport loss is not a product observation', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-browser-transport-'));
  const marker = join(dir, 'observation');
  let mode: 'ok' | 'reset' = 'ok';
  const server = createServer((request, response) => {
    if (request.url === '/agent-company/api/state') {
      if (mode === 'ok') {
        response.writeHead(200, { 'content-type': 'application/json' });
        response.end('{"boards":{"list":[]},"repositories":[]}');
      } else {
        response.writeHead(200, { 'content-type': 'application/json', 'content-length': '1000' });
        response.write('{"boards":');
        setTimeout(() => response.destroy(), 20);
      }
      return;
    }
    response.writeHead(200, { 'content-type': 'text/html' });
    response.end('<script>fetch("/agent-company/api/state", { headers: { "AC-View": "board" } }).catch(() => {})</script>');
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing local server address');
  const origin = `http://127.0.0.1:${address.port}`;
  const context = await browser.newContext();
  const page = await context.newPage();
  page.setDefaultTimeout(50);
  try {
    await loadState(origin, 'key', undefined);
    mode = 'reset';
    const transport = trackTransport(page, origin);
    const failed = page.waitForEvent('requestfailed', { timeout: 1000 });
    await page.goto(origin, { timeout: 1000 });
    await failed;
    page.setDefaultTimeout(50);
    await expect(whole(page, marker, transport)).rejects.toThrow('browser request failed');
    await expect(readFile(marker, 'utf8')).rejects.toThrow();
  } finally {
    await context.close();
    await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await rm(dir, { recursive: true, force: true });
  }
});

test('a recovered transport failure does not hide duplicate controls', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-recovered-'));
  const marker = join(dir, 'observation');
  let requests = 0;
  const server = createServer((request, response) => {
    if (request.url === '/agent-company/api/state') {
      requests += 1;
      if (requests === 1) {
        response.writeHead(200, { 'content-type': 'application/json', 'content-length': '1000' });
        response.write('{"boards":');
        setTimeout(() => response.destroy(), 20);
      } else {
        response.writeHead(200, { 'content-type': 'application/json' });
        response.end('{"boards":{"list":[]},"repositories":[]}');
      }
      return;
    }
    response.writeHead(200, { 'content-type': 'text/html' });
    response.end(`<script>
      addEventListener('load', async () => {
        await fetch('/agent-company/api/state', { headers: { 'AC-View': 'board' } }).catch(() => {});
        await fetch('/agent-company/api/state', { headers: { 'AC-View': 'board' } });
        document.body.innerHTML = '<button>Open goals and conversations</button><button>Open goals and conversations</button>';
      });
    </script>`);
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing local server address');
  const origin = `http://127.0.0.1:${address.port}`;
  const context = await browser.newContext();
  const page = await context.newPage();
  try {
    const transport = trackTransport(page, origin);
    transport.reset();
    await page.goto(origin);
    await page.waitForFunction(() => document.querySelectorAll('button').length === 2);
    await page.waitForTimeout(20);
    page.setDefaultTimeout(1000);
    await expect(whole(page, marker, transport)).rejects.toThrow(/strict mode violation/);
    expect(await readFile(marker, 'utf8')).toContain('strict mode violation');
  } finally {
    await context.close();
    await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await rm(dir, { recursive: true, force: true });
  }
});

test('an unrelated transport failure does not hide a missing region', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-unrelated-'));
  const marker = join(dir, 'observation');
  const server = createServer((request, response) => {
    if (request.url === '/agent-company/api/state') {
      response.writeHead(200, { 'content-type': 'application/json' });
      response.end('{"boards":{"list":[]},"repositories":[]}');
    } else if (request.url === '/optional') {
      response.writeHead(200, { 'content-length': '100' });
      response.write('{');
      setTimeout(() => response.destroy(), 20);
    } else {
      response.writeHead(200, { 'content-type': 'text/html' });
      response.end(`<script>addEventListener('load', async () => {
        await fetch('/agent-company/api/state', { headers: { 'AC-View': 'board' } });
        await fetch('/optional').catch(() => {});
        document.body.innerHTML = '<div aria-label="Different screen">missing whiteboard</div>';
      });</script>`);
    }
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing local server address');
  const origin = `http://127.0.0.1:${address.port}`;
  const context = await browser.newContext();
  const page = await context.newPage();
  try {
    const transport = trackTransport(page, origin);
    transport.reset();
    const failed = page.waitForEvent('requestfailed');
    await page.goto(origin);
    await failed;
    await page.waitForFunction(() => document.body.textContent?.includes('missing whiteboard'));
    page.setDefaultTimeout(500);
    await expect(whole(page, marker, transport)).rejects.toThrow(/locator.waitFor: Timeout/);
    expect(await readFile(marker, 'utf8')).toContain('locator.waitFor: Timeout');
  } finally {
    await context.close();
    await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await rm(dir, { recursive: true, force: true });
  }
});

test('optional scripts and fonts do not hide a missing region', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-optional-'));
  const marker = join(dir, 'observation');
  const failed: string[] = [];
  const server = createServer((request, response) => {
    if (request.url === '/agent-company/api/state') {
      response.writeHead(200, { 'content-type': 'application/json' });
      response.end('{"boards":{"list":[]},"repositories":[]}');
    } else if (request.url === '/agent-company/optional.js' || request.url === '/agent-company/optional.woff2') {
      response.writeHead(200, { 'content-length': '1000' });
      response.write('partial');
      setTimeout(() => response.destroy(), 20);
    } else {
      response.writeHead(200, { 'content-type': 'text/html' });
      response.end(`<style>@font-face { font-family: Optional; src: url('/agent-company/optional.woff2'); }</style>
        <script async src="/agent-company/optional.js"></script>
        <div style="font-family: Optional">font probe</div>
        <div aria-label="Different screen">missing whiteboard</div>`);
    }
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing local server address');
  const origin = `http://127.0.0.1:${address.port}`;
  const context = await browser.newContext();
  const page = await context.newPage();
  page.on('requestfailed', request => { if (request.url().includes('optional.')) failed.push(request.url()); });
  try {
    const transport = trackTransport(page, origin);
    transport.reset();
    await page.goto(origin);
    await expect.poll(() => failed.length, { timeout: 2000 }).toBe(2);
    page.setDefaultTimeout(500);
    await expect(whole(page, marker, transport)).rejects.toThrow(/locator.waitFor: Timeout/);
    expect(await readFile(marker, 'utf8')).toContain('locator.waitFor: Timeout');
  } finally {
    await context.close();
    await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await rm(dir, { recursive: true, force: true });
  }
});

test('a recovered state request still lets a missing region become an observation', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-recovered-region-'));
  const marker = join(dir, 'observation');
  let requests = 0;
  const server = createServer((request, response) => {
    if (request.url === '/agent-company/api/state') {
      requests += 1;
      if (requests === 1) {
        response.writeHead(200, { 'content-type': 'application/json', 'content-length': '1000' });
        response.write('{"boards":');
        setTimeout(() => response.destroy(), 20);
      } else {
        response.writeHead(200, { 'content-type': 'application/json' });
        response.end('{"boards":{"list":[]},"repositories":[]}');
      }
    } else {
      response.writeHead(200, { 'content-type': 'text/html' });
      response.end(`<script>addEventListener('load', async () => {
        await fetch('/agent-company/api/state', { headers: { 'AC-View': 'board' } }).catch(() => {});
        await fetch('/agent-company/api/state', { headers: { 'AC-View': 'board' } });
        document.body.innerHTML = '<div aria-label="Different screen">missing whiteboard</div>';
      });</script>`);
    }
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing local server address');
  const origin = `http://127.0.0.1:${address.port}`;
  const context = await browser.newContext();
  const page = await context.newPage();
  try {
    const transport = trackTransport(page, origin);
    transport.reset();
    await page.goto(origin);
    await page.waitForFunction(() => document.body.textContent?.includes('missing whiteboard'));
    page.setDefaultTimeout(500);
    await expect(whole(page, marker, transport)).rejects.toThrow(/locator.waitFor: Timeout/);
    expect(await readFile(marker, 'utf8')).toContain('locator.waitFor: Timeout');
  } finally {
    await context.close();
    await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await rm(dir, { recursive: true, force: true });
  }
});

test('a late failure from the previous navigation cannot explain the next screen', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-previous-'));
  const marker = join(dir, 'observation');
  const server = createServer((request, response) => {
    if (request.url === '/agent-company/api/state') {
      response.writeHead(200, { 'content-type': 'application/json', 'content-length': '1000' });
      response.write('{"boards":');
      setTimeout(() => response.destroy(), 20);
    } else if (request.url === '/first') {
      response.writeHead(200, { 'content-type': 'text/html' });
      response.end("<script>fetch('/agent-company/api/state', { headers: { 'AC-View': 'board' } });</script><div>first screen</div>");
    } else {
      response.writeHead(200, { 'content-type': 'text/html' });
      response.end('<div aria-label="Different screen">missing whiteboard</div>');
    }
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing local server address');
  const origin = `http://127.0.0.1:${address.port}`;
  const context = await browser.newContext();
  const page = await context.newPage();
  try {
    const transport = trackTransport(page, origin);
    transport.reset();
    await page.goto(`${origin}/first`);
    transport.reset();
    await page.goto(`${origin}/second`);
    await page.waitForTimeout(30);
    page.setDefaultTimeout(500);
    await expect(whole(page, marker, transport)).rejects.toThrow(/locator.waitFor: Timeout/);
    expect(await readFile(marker, 'utf8')).toContain('locator.waitFor: Timeout');
  } finally {
    await context.close();
    await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await rm(dir, { recursive: true, force: true });
  }
});

test('an unusable access-key control is a product observation', async ({ page }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-control-'));
  const marker = join(dir, 'observation');
  try {
    page.setDefaultTimeout(500);
    await page.setContent('<label>Access key <span>not editable</span></label>');
    await expect(observed(marker, () => page.getByText('not editable').fill('key'))).rejects.toThrow(/not an <input/);
    expect(await readFile(marker, 'utf8')).toContain('not an <input');
    for (const control of ['<input type="checkbox">', '<input type="number">']) {
      await rm(marker, { force: true });
      await page.setContent(`<label>Access key ${control}</label>`);
      await expect(observed(marker, () => page.getByLabel('Access key', { exact: true }).fill('secret'))).rejects.toThrow();
      const message = await readFile(marker, 'utf8');
      expect(message).toContain(control.includes('checkbox') ? 'cannot be filled' : 'Cannot type text');
    }
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test('an interrupted application script is transport loss', async ({ browser }) => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-script-'));
  const marker = join(dir, 'observation');
  let interrupt = false;
  const server = createServer((request, response) => {
    if (request.url === '/agent-company/api/state') {
      response.writeHead(200, { 'content-type': 'application/json' });
      response.end('{"boards":{"list":[]},"repositories":[]}');
    } else if (request.url === '/agent-company/_app/application.js' && interrupt) {
      response.writeHead(200, { 'content-type': 'text/javascript', 'content-length': '1000' });
      response.write('const ready = ');
      setTimeout(() => response.destroy(), 20);
    } else if (request.url === '/agent-company/_app/application.js') {
      response.writeHead(200, { 'content-type': 'text/javascript' });
      response.end('window.ready = true;');
    } else {
      response.writeHead(200, { 'content-type': 'text/html' });
      response.end('<script src="/agent-company/_app/application.js"></script><button disabled>Connect</button>');
    }
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing local server address');
  const origin = `http://127.0.0.1:${address.port}`;
  const context = await browser.newContext();
  const page = await context.newPage();
  page.setDefaultTimeout(50);
  try {
    await loadState(origin, 'key', undefined);
    interrupt = true;
    const transport = trackTransport(page, origin);
    transport.reset();
    const failed = page.waitForEvent('requestfailed', { timeout: 1000 });
    await page.goto(origin, { timeout: 1000 });
    await failed;
    await expect(whole(page, marker, transport)).rejects.toThrow('browser request failed');
    await expect(readFile(marker, 'utf8')).rejects.toThrow();
  } finally {
    await context.close();
    await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await rm(dir, { recursive: true, force: true });
  }
});

test('candidate state failures are observations while transport failure is not', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-state-'));
  const status = join(dir, 'status');
  const truncated = join(dir, 'truncated');
  const malformed = join(dir, 'malformed');
  const transport = join(dir, 'transport');
  let mode: 'status' | 'truncated' | 'malformed' = 'status';
  const server = createServer((_request, response) => {
    if (mode === 'status') {
      response.statusCode = 500;
      response.end();
    } else if (mode === 'truncated') {
      response.writeHead(200, { 'content-type': 'application/json', 'content-length': '1000' });
      response.write('{"boards":');
      setTimeout(() => response.destroy(), 20);
    } else {
      response.writeHead(200, { 'content-type': 'application/json' });
      response.end('{');
    }
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing local server address');
  const origin = `http://127.0.0.1:${address.port}`;
  try {
    await expect(loadState(origin, 'key', status)).rejects.toThrow('Cannot read state');
    expect(await readFile(status, 'utf8')).toContain('Cannot read state');
    mode = 'truncated';
    await expect(loadState(origin, 'key', truncated)).rejects.toThrow();
    await expect(readFile(truncated, 'utf8')).rejects.toThrow();
    mode = 'malformed';
    await expect(loadState(origin, 'key', malformed)).rejects.toThrow();
    expect(await readFile(malformed, 'utf8')).toContain('JSON');
    await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await expect(loadState(origin, 'key', transport)).rejects.toThrow();
    await expect(readFile(transport, 'utf8')).rejects.toThrow();
  } finally {
    if (server.listening) await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await rm(dir, { recursive: true, force: true });
  }
});

test('capture persists completed measurements before bounded teardown', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-measurements-'));
  const output = join(dir, 'measurements.json');
  const complete = join(dir, 'complete');
  const report = [{ screen: 'level0', size: '1280x800', file: 'level0-1280x800.png' }];
  try {
    await persistCapture(output, complete, report);
    expect(await closeWithin({ close: async () => { throw new Error('shutdown failed'); } }, 20)).toBe(false);
    expect(JSON.parse(await readFile(output, 'utf8'))).toEqual(report);
    expect(await readFile(complete, 'utf8')).toBe('complete');
    const oldOutput = join(dir, 'old-measurements.json');
    await persistCapture(oldOutput, undefined, report);
    expect(JSON.parse(await readFile(oldOutput, 'utf8'))).toEqual(report);
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('failed capture cleanup preserves the original cause', async () => {
  const original = new Error('browser launch failed');
  await expect(finishFailure(original, [{ close: async () => { throw new Error('cleanup failed'); } }])).rejects.toBe(original);
});

test('hanging capture teardown has a bounded deadline', async () => {
  const started = Date.now();
  expect(await closeWithin({ close: () => new Promise(() => {}) }, 20)).toBe(false);
  expect(Date.now() - started).toBeLessThan(1000);
});
