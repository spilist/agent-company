import { defineConfig, chromium, type BrowserContext, type Page, type Locator, type Request } from '@playwright/test';
export default defineConfig({
  testDir: './tests', outputDir: '../target/web-test-results', fullyParallel: true, workers: process.env.CI ? 4 : undefined,
  use: { browserName: 'chromium', headless: true },
  expect: { timeout: 10000 },
  reporter: 'list',
});

import type { Workspace } from './src/workspace.ts';
import { existsSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

type Screen = { name: string; goto: string; wait: string; role?: 'heading' | 'complementary'; open?: 'files' | 'links' };

// The CLI runs this module directly. Playwright imports only the config for tests.
const root = '/agent-company/';
const part = encodeURIComponent;
function addressOf(data: Workspace, key: string, thread?: string) {
  const repository = data.boards.list.find(b => b.key === key)?.repository ?? '';
  return root + [repository, key, thread ?? ''].filter(Boolean).map(part).join('/');
}

function screens(data: Workspace) {
  const repository = data.repositories.find(r => r.checkout) ?? data.repositories[0];
  const goal = data.boards.list.find(b => b.kind === 'goal');
  const board = goal ?? data.boards.list[0];
  const thread = board?.threads[0];
  const list: Screen[] = [{ name: 'level0', goto: root, wait: 'Everything else whiteboard' }];
  if (repository) list.push({ name: 'repository', goto: root + part(repository.slug), wait: repository.slug, role: 'heading' });
  if (board) list.push({ name: 'goal-board', goto: addressOf(data, board.key), wait: `${board.title} whiteboard` });
  if (board && thread) list.push({ name: 'postit', goto: addressOf(data, board.key, thread), wait: 'Selected conversation', role: 'complementary' });
  if (repository) list.push({ name: 'files', goto: root + part(repository.slug), wait: 'Files', open: 'files' });
  list.push({ name: 'links', goto: root, wait: 'Links', open: 'links' });
  return list;
}

// Product-rule checks that can be decided on the rendered DOM (Standing Decisions).
function measure(page: Page) {
  return page.evaluate(() => {
    // Conversation prose is the person's words; the product rules bind the
    // board chrome around them, so read the chrome without the post-its, pane
    // and message bodies.
    const clone = document.body.cloneNode(true) as HTMLElement;
    clone.querySelectorAll('.note, .pane, .canvas, .message').forEach(el => el.remove());
    // A condition line's text is written content (it may quote a banned number
    // as its subject); the unsourced-numbers rule binds the generated chrome
    // around conditions, not the quoted text inside them.
    clone.querySelectorAll('.conds li, .conditions li, .goal-conditions li').forEach(li => {
      [...li.querySelectorAll(':scope > span')].filter(s => !s.querySelector('[data-square]')).forEach(s => s.remove());
    });
    // Localized dates can look like ratios. A detached clone also loses
    // rendered line breaks, letting counts in unrelated rows supply evidence.
    clone.querySelectorAll('code[data-schedule]').forEach(el => el.replaceWith(' '));
    clone.querySelectorAll<HTMLTimeElement>('time[datetime]').forEach(el => {
      if (Number.isFinite(Date.parse(el.dateTime))) el.replaceWith(' ');
    });
    clone.querySelectorAll('li, p, tr, section, article, div, h1, h2, h3, summary').forEach(el => {
      el.before('\n');
      el.after('\n');
    });
    const chrome = clone.textContent;
    const squares = [...document.querySelectorAll('[data-square]')].map(el => el.textContent.trim());
    const boards = [...document.querySelectorAll('[data-board]')];
    const duplicateThread = boards.some(b => {
      const ids = [...b.querySelectorAll('[data-thread]')].map(el => el.getAttribute('data-thread'));
      return new Set(ids).size !== ids.length;
    });
    // A board's "N conversations" line must count what the board draws (numbers need sources).
    const boardCounts = boards.length ? boards.map(b => {
      const line = [...b.querySelectorAll('*')].map(el => el.textContent.trim()).find(t => /^\d+ conversations?$/.test(t));
      const count = line ? Number(line.split(' ')[0]) : null;
      return { count, drawn: b.querySelectorAll('[data-thread]').length };
    }) : [];
    const controls = [...document.querySelectorAll('button, a, input, textarea, select')].filter(el => {
      const r = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      // Inline links, heading and breadcrumb links, and underlined text are read
      // text (the product styles every link as ink with an underline); the 44px
      // touch target covers controls, not words.
      const heading = el.tagName === 'A' && el.closest('h1, h2, h3, .repo-heading');
      const underlined = (style.textDecorationLine ?? '').includes('underline');
      return r.width > 0 && r.height > 0 && style.visibility !== 'hidden' && !underlined && (el.tagName !== 'A' || (style.display !== 'inline' && !heading));
    }).map(el => {
      const r = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      // Match the report precision: getBoundingClientRect carries about 0.0001px
      // of float error, so 43.9999 must read as the 44px the layout produced.
      return { size: Math.round(Math.min(r.width, r.height) * 1000) / 1000, name: (el.getAttribute('aria-label') || el.textContent || el.tagName).trim().slice(0, 30), width: Math.round(r.width * 10) / 10, height: Math.round(r.height * 10) / 10, minHeight: style.minHeight, minWidth: style.minWidth, display: style.display };
    }).sort((a, b) => a.size - b.size);
    const onScreen = (el: Element) => {
      const r = el.getBoundingClientRect(), style = getComputedStyle(el);
      return r.width > 0 && r.height > 0 && style.display !== 'none' && style.visibility !== 'hidden' && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
    };
    const destinations = [...document.querySelectorAll<HTMLElement>('[data-destination]')];
    const shortcuts = [...document.querySelectorAll<HTMLElement>('[data-shortcut-for]')].filter(onScreen).map(el => ({ to: el.dataset.shortcutFor ?? '', arrives: destinations.some(d => d.dataset.destination === el.dataset.shortcutFor), destinationOnScreen: destinations.some(d => d.dataset.destination === el.dataset.shortcutFor && onScreen(d)) }));
    return {
      overflow: document.documentElement.scrollWidth - innerWidth,
      squares,
      duplicateThread,
      boardCounts,
      smallestControls: controls.slice(0, 6),
      shortcuts,
      chrome,
    };
  });
}

function errorText(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

export type Transport = {
  reset(): void;
  failure(): Error | undefined;
  product(): Error | undefined;
};

function transportIdentity(page: Page, request: Request, origin: string) {
  try {
    const url = new URL(request.url());
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return false;
    if (url.origin !== new URL(origin).origin || request.frame() !== page.mainFrame()) return false;
    if (url.pathname === '/agent-company/api/state') {
      if (!['fetch', 'xhr'].includes(request.resourceType())) return false;
      const view = request.headers()['ac-view']?.toLowerCase();
      if (view !== 'first' && view !== 'board') return false;
      return `state ${request.method()} ${url.href} ${view}`;
    }
    if (request.isNavigationRequest()) {
      return url.pathname === '/agent-company' || url.pathname.startsWith('/agent-company/')
        ? `document ${request.method()} ${url.href}` : false;
    }
    const application = url.pathname.startsWith('/agent-company/_app/');
    const required = (application && ['script', 'stylesheet'].includes(request.resourceType()))
      || (url.pathname === '/agent-company/theme-init.js' && request.resourceType() === 'script');
    return required ? `${request.resourceType()} ${request.method()} ${url.href}` : false;
  } catch {
    return false;
  }
}

export function trackTransport(page: Page, origin: string): Transport {
  let epoch = 0;
  let sequence = 0;
  const requests = new WeakMap<Request, { epoch: number; sequence: number }>();
  const statuses = new WeakMap<Request, number>();
  const successes = new Map<string, number>();
  const failures = new Map<Request, { error: Error; sequence: number }>();
  const confirmed = new Map<Request, { error: Error; sequence: number }>();
  page.on('request', request => requests.set(request, { epoch, sequence: ++sequence }));
  page.on('response', response => {
    const request = response.request();
    const status = response.status();
    statuses.set(request, status);
    const requestOrder = requests.get(request);
    const identity = transportIdentity(page, request, origin);
    if (requestOrder?.epoch !== epoch || !identity) return;
    if (status >= 400) {
      confirmed.set(request, {
        sequence: requestOrder.sequence,
        error: new Error(`browser request returned HTTP ${status} (${request.url()})`),
      });
    } else if (identity.startsWith('state ') && status >= 200 && status < 300
      && typeof response.json === 'function') {
      void response.json().catch(error => {
        if (requestOrder.epoch !== epoch
          || !(error instanceof SyntaxError || /Unexpected (token|end)|JSON/.test(errorText(error)))) return;
        confirmed.set(request, {
          sequence: requestOrder.sequence,
          error: new Error(`Malformed browser state response: ${errorText(error)} (${request.url()})`),
        });
      });
    }
  });
  page.on('requestfailed', request => {
    const requestOrder = requests.get(request);
    const identity = transportIdentity(page, request, origin);
    if (requestOrder?.epoch !== epoch || !identity) return;
    if ((successes.get(identity) ?? 0) > requestOrder.sequence) return;
    failures.set(request, {
      sequence: requestOrder.sequence,
      error: new Error(
        `browser request failed: ${request.failure()?.errorText ?? 'transport lost'} (${request.url()})`,
      ),
    });
  });
  page.on('requestfinished', request => {
    const requestOrder = requests.get(request);
    const identity = transportIdentity(page, request, origin);
    const status = statuses.get(request);
    if (requestOrder?.epoch !== epoch || !identity || !status || status < 200 || status >= 400) return;
    successes.set(identity, Math.max(successes.get(identity) ?? 0, requestOrder.sequence));
    for (const [failed, failure] of failures) {
      if (failure.sequence < requestOrder.sequence
        && transportIdentity(page, failed, origin) === identity) failures.delete(failed);
    }
  });
  return {
    reset() { epoch += 1; failures.clear(); successes.clear(); confirmed.clear(); },
    product() {
      return [...confirmed.values()].sort((left, right) => right.sequence - left.sequence)[0]?.error;
    },
    failure() {
      const observed = [...confirmed.values()].sort((left, right) => right.sequence - left.sequence)[0];
      if (observed) return observed.error;
      for (const [, failure] of failures) {
        return failure.error;
      }
    },
  };
}

function isStrictProduct(error: unknown) {
  return error instanceof Error && error.message.includes('strict mode violation');
}

function isProductFailure(error: unknown) {
  return error instanceof Error && (error.name === 'TimeoutError' || error.message.includes('strict mode violation'));
}

function isIncompatibleControl(error: unknown) {
  return error instanceof Error && [
    'not an <input', 'not a <textarea', 'not a <select', 'not a <button', 'not an <a',
    'cannot be filled', 'Cannot type text into input[type=',
  ].some(text => error.message.includes(text));
}

async function markObservation(observation: string | undefined, error: unknown) {
  if (observation) await writeFile(observation, errorText(error));
}

export async function observed<T>(observation: string | undefined, action: () => Promise<T>, transport?: Transport) {
  try {
    return await action();
  } catch (error) {
    if (isProductFailure(error)) {
      if (isStrictProduct(error)) {
        await markObservation(observation, error);
      } else if (isIncompatibleControl(error)) {
        await markObservation(observation, error);
      } else {
        const product = transport?.product();
        if (product) {
          await markObservation(observation, product);
          throw product;
        }
        const failed = transport?.failure();
        if (failed) throw failed;
        await markObservation(observation, error);
      }
    } else if (isIncompatibleControl(error)) {
      await markObservation(observation, error);
    }
    throw error;
  }
}

export async function closeWithin(closable: { close(): Promise<unknown> }, milliseconds = 2000) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      closable.close().then(() => true, () => false),
      new Promise<false>(resolve => { timer = setTimeout(() => resolve(false), milliseconds); }),
    ]);
  } finally {
    if (timer) clearTimeout(timer);
  }
}

export async function persistCapture(output: string, complete: string | undefined, report: unknown) {
  await writeFile(output, JSON.stringify(report));
  if (complete) await writeFile(complete, 'complete');
}

export async function finishFailure(error: unknown, closables: { close(): Promise<unknown> }[]) {
  await Promise.all(closables.map(closable => closeWithin(closable)));
  throw error;
}

export async function loadState(origin: string, token: string, observation: string | undefined, fetcher: typeof fetch = fetch) {
  const response = await fetcher(`${origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${token}` } });
  if (!response.ok) {
    const error = new Error(`Cannot read state: ${response.status}`);
    await markObservation(observation, error);
    throw error;
  }
  const body = await response.text();
  try {
    return screens(JSON.parse(body) as Workspace);
  } catch (error) {
    await markObservation(observation, error);
    throw error;
  }
}

// A phone at the root first reads only its decisions and boards; the stills are of the full board.
export async function whole(page: Page, observation?: string, transport?: Transport) {
  const rest = page.getByRole('button', { name: /^Open (new request, )?goals and conversations$/ });
  const board = page.getByRole('region', { name: 'Everything else whiteboard', exact: true });
  await observed(observation, async () => {
    await board.or(rest).first().waitFor({ state: 'visible' });
    if (await rest.isVisible()) await rest.click();
    await board.waitFor({ state: 'visible' });
  }, transport);
}

export async function missingRegion(page: Page, screen: Screen, observation: string | undefined) {
  let failure = new Error(`screen ${screen.name} at ${page.url()}: expected region missing`);
  await markObservation(observation, failure);
  try {
    const regions = await page.locator('[aria-label]').evaluateAll(all => all.map(el => el.getAttribute('aria-label')));
    failure = new Error(`screen ${screen.name} at ${page.url()}: expected region missing; page regions: ${regions.join(', ')}`);
  } catch {}
  await markObservation(observation, failure);
  throw failure;
}

async function openScreen(page: Page, screen: Screen, origin: string, observation: string | undefined, transport: Transport) {
  transport.reset();
  await page.goto(`${origin}${screen.goto}`);
  if (screen.goto === root && !screen.open) await whole(page, observation, transport);
  const until = async (locate: Locator) => {
    try {
      await locate.waitFor({ state: 'visible' });
    } catch (error) {
      if (!isProductFailure(error)) throw error;
      if (transport.product()) {
        await markObservation(observation, transport.product());
        throw transport.product();
      }
      if (!isStrictProduct(error) && transport.failure()) throw transport.failure();
      await missingRegion(page, screen, observation);
    }
  };
  if (screen.open === 'files') {
    await observed(observation, () => page.getByRole('button', { name: 'Files', exact: true }).click(), transport);
    await until(page.getByRole('dialog', { name: 'Project files', exact: true }));
  } else if (screen.open === 'links') {
    await observed(observation, () => page.getByRole('button', { name: 'Links' }).click(), transport);
    await until(page.getByRole('region', { name: 'Links', exact: true }));
  } else {
    await until(page.getByRole(screen.role ?? 'region', { name: screen.wait, exact: true }));
  }
  await page.evaluate(() => scrollTo(0, 0));
}

type BrowserRegistry = { findExecutable(name: string): { executablePath(): string | undefined } };

function captureExecutable() {
  const core = createRequire(import.meta.url)('playwright-core/lib/coreBundle') as { registry: { registry: BrowserRegistry } };
  const shell = core.registry.registry.findExecutable('chromium-headless-shell').executablePath();
  return shell && existsSync(shell) ? shell : chromium.executablePath();
}

export async function launchCaptureBrowser(owner?: string) {
  let executablePath: string | undefined;
  if (owner) {
    const executable = captureExecutable();
    const quote = (value: string) => `'${value.replaceAll("'", "'\\''")}'`;
    executablePath = join(dirname(owner), `browser-${process.pid}`);
    await writeFile(executablePath, `#!/bin/sh\nprintf '%s\\n' "$$" > ${quote(owner)}\nexec ${quote(executable)} "$@"\n`, { mode: 0o700 });
  }
  return chromium.launch({ executablePath, args: ['--disable-partial-raster'] });
}

if (import.meta.main) {
  const { AC_LOOK_ORIGIN: origin, AC_LOOK_TOKEN: token, AC_LOOK_OUTDIR: outdir, AC_LOOK_MEASUREMENTS: output, AC_LOOK_OBSERVATION: observation, AC_LOOK_COMPLETE: complete } = process.env;
  if (!origin || !token || !outdir || !output) throw new Error('Missing capture parameters');
  const screensOf = await loadState(origin, token, observation);
  const sizes = [
    { name: '390x844-touch', viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true },
    { name: '1280x800', viewport: { width: 1280, height: 800 } },
  ];
  const browser = await launchCaptureBrowser(process.env.AC_LOOK_BROWSER_OWNER);
  const report = [];
  const contexts: BrowserContext[] = [];
  try {
    for (const size of sizes) {
      const context = await browser.newContext(size);
      contexts.push(context);
      const page = await context.newPage();
      const transport = trackTransport(page, origin);
      transport.reset();
      await page.goto(`${origin}${root}`);
      await observed(observation, async () => {
        await page.getByLabel('Access key', { exact: true }).fill(token);
        await page.getByRole('button', { name: 'Connect', exact: true }).click();
      }, transport);
      await whole(page, observation, transport);
      for (const screen of screensOf) {
        await openScreen(page, screen, origin, observation, transport);
        const file = `${screen.name}-${size.name}.png`;
        await page.screenshot({ path: join(outdir, file) });
        report.push({ screen: screen.name, size: size.name, file, ...await measure(page) });
      }
    }
  } catch (error) {
    await finishFailure(error, [...contexts, browser]);
  }
  await persistCapture(output, complete, report);
  const closed = await Promise.all([...contexts, browser].map(closable => closeWithin(closable)));
  if (!closed.every(Boolean)) process.exit(0);
}
