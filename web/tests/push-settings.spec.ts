import { expect, test, type Page } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { Fixture, pauseClock } from './workspace-fixture.ts';
import { captureShot } from './comment-fixture.ts';

async function pushBrowser(page: Page) {
  await page.addInitScript(() => {
    Object.defineProperty(window, 'Notification', { value: { get permission() { return sessionStorage.getItem('testPermission') ?? 'default'; }, requestPermission: async () => 'granted' } });
    Object.defineProperty(window, 'PushManager', { value: function PushManager() {} });
    const previous = { endpoint: 'https://push.test/ac', options: { applicationServerKey: new Uint8Array([1, 2, 3]).buffer }, getKey: () => new Uint8Array([1, 2, 3]).buffer, unsubscribe: async () => { Object.assign(window, { oldUnsubscribed: true }); return true; } };
    Object.defineProperty(navigator, 'serviceWorker', { value: { getRegistration: async () => undefined, register: async () => ({ active: true, pushManager: { getSubscription: async () => previous, subscribe: async () => previous } }) } });
    const original = window.open;
    window.open = (url, target, features) => {
      const popup = original.call(window, 'about:blank', target, features);
      Object.assign(window, { testPopup: popup, testPopupUrl: String(url) });
      return popup;
    };
  });
}

test('device settings preserve the selected route on errors and verify Overlord enrollment replies', async ({ page }) => {
  const fixture = new Fixture();
  const writes: Record<string, unknown>[] = [];
  let stored = { route: 'off', decisions: true, comments: false };
  let refuse = false;
  let vapid = 'AQID';
  try {
    await fixture.start();
    await pushBrowser(page);
    await page.route('**/api/state*', async route => {
      const response = await route.fetch();
      if (response.status() !== 200) { await route.fulfill({ response }); return; }
      const json = await response.json(); json.overlord = 'https://overlord.test';
      await route.fulfill({ response, json });
    });
    await page.route('**/api/push/vapid', route => route.fulfill({ json: { publicKey: vapid } }));
    await page.route('**/api/push/settings/*', async route => {
      if (route.request().method() === 'GET') { await route.fulfill({ json: { ...stored, delivery: { dropped: 2, uncertainExpired: 1, rejected: 3, captureFailed: 6, uncertain: 4, retrying: 5 } } }); return; }
      if (route.request().method() === 'DELETE') {
        if (refuse) await route.fulfill({ status: 500, json: { error: 'Forget failed' } });
        else { stored = { route: 'off', decisions: true, comments: true }; await route.fulfill({ json: {} }); }
        return;
      }
      const body = route.request().postDataJSON() as Record<string, unknown>;
      writes.push(body);
      if (refuse) { await route.fulfill({ status: 500, json: { error: 'Save failed' } }); return; }
      stored = { route: String(body.route), decisions: Boolean(body.decisions), comments: Boolean(body.comments) };
      await route.fulfill({ json: stored });
    });
    await fixture.connect(page);
    const manifestHref = await page.locator('link[rel=manifest]').getAttribute('href');
    expect(manifestHref).toBe('/agent-company/manifest.webmanifest');
    const manifestResponse = await page.request.get(new URL(manifestHref!, fixture.origin).href);
    expect(manifestResponse.ok()).toBe(true);
    const manifest = await manifestResponse.json();
    expect(manifest).toMatchObject({ start_url: '/agent-company/', scope: '/agent-company/', display: 'standalone' });
    for (const icon of manifest.icons) {
      const response = await page.request.get(new URL(icon.src, manifestResponse.url()).href);
      expect(response.ok()).toBe(true);
      expect(response.headers()['content-type']).toContain('image/png');
    }
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await expect(page.getByText(/On iPhone or iPad, first add this page to the Home Screen/)).toBeVisible();
    await page.getByText('Alert delivery record', { exact: true }).click();
    await expect(page.getByText(/5 notifications are retrying; 4 may have been delivered/)).toBeVisible();
    await expect(page.getByText(/3 notifications were rejected, 2 were dropped/)).toBeVisible();
    const delivery = page.getByRole('combobox', { name: 'Notification delivery' });
    await expect(delivery).toHaveValue('off');
    await delivery.selectOption('ac');
    await expect(delivery).toHaveValue('ac');
    expect(writes.at(-1)).toMatchObject({ route: 'ac', subscription: { endpoint: 'https://push.test/ac' } });
    expect(writes.at(-1)).toMatchObject({ route: 'ac', comments: false });
    refuse = true;
    await delivery.selectOption('off');
    await expect(page.getByRole('region', { name: 'Notifications' }).getByRole('alert').filter({ hasText: 'Save failed' })).toBeVisible();
    await expect(delivery).toHaveValue('ac');
    refuse = false;
    await delivery.selectOption('overlord');
    const count = writes.length;
    const nonce = await page.evaluate(() => new URL((window as unknown as { testPopupUrl: string }).testPopupUrl).hash.split('=')[1]);
    expect(nonce).toMatch(/^[0-9a-f]{64}$/);
    await page.evaluate(({ nonce }) => {
      const popup = (window as unknown as { testPopup: Window }).testPopup;
      const send = (origin: string, source: Window, value: string) => window.dispatchEvent(new MessageEvent('message', { origin, source, data: { type: 'ac-push-enrollment', nonce: value, endpoint: 'https://push.test/overlord' } }));
      send('https://wrong.test', popup, nonce);
      send('https://overlord.test', window, nonce);
      send('https://overlord.test', popup, '0'.repeat(64));
    }, { nonce });
    await expect(delivery).toBeDisabled();
    expect(writes).toHaveLength(count);
    await page.evaluate(({ nonce }) => {
      const popup = (window as unknown as { testPopup: Window }).testPopup;
      window.dispatchEvent(new MessageEvent('message', { origin: 'https://overlord.test', source: popup, data: { type: 'ac-push-enrollment', nonce, endpoint: 'https://push.test/overlord' } }));
      popup.close();
    }, { nonce });
    await expect(delivery).toHaveValue('overlord');
    expect(writes.at(-1)).toMatchObject({ route: 'overlord', comments: false, overlordEndpoint: 'https://push.test/overlord' });
    const initialDevice = await page.evaluate(() => localStorage.getItem('ac.push.device'));
    refuse = true;
    await page.getByRole('button', { name: 'Forget this device' }).click();
    await expect(page.getByRole('region', { name: 'Notifications' }).getByRole('alert').filter({ hasText: 'Forget failed' })).toBeVisible();
    expect(await page.evaluate(() => localStorage.getItem('ac.push.device'))).toBe(initialDevice);
    await expect(delivery).toHaveValue('overlord');
    refuse = false;
    await page.getByRole('button', { name: 'Forget this device' }).click();
    await expect(page.getByRole('status').filter({ hasText: 'This device was forgotten.' })).toBeVisible();
    expect(await page.evaluate(() => localStorage.getItem('ac.push.device'))).toBeNull();
    await expect(delivery).toHaveValue('off');
    vapid = 'BAUG';
    await delivery.selectOption('ac');
    await expect(delivery).toHaveValue('ac');
    expect(await page.evaluate(() => (window as unknown as { oldUnsubscribed: boolean }).oldUnsubscribed)).toBe(true);
    expect(await page.evaluate(() => localStorage.getItem('ac.push.device'))).not.toBe(initialDevice);

  } finally { await fixture.closeRouted(page); }
});

test('worker waits for the visible conversation instead of trusting the first document URL', async () => {
  const code = await readFile('static/sw.js', 'utf8');
  const origin = 'https://ac.test';
  const target = origin + '/agent-company/ac/mission:test/thread';
  const other = origin + '/agent-company/other';
  async function click(clients: { url: string; match?: boolean; deliver?: boolean }[], url = target, overtake = false) {
    const handlers: Record<string, (event: any) => void> = {};
    const actions: string[] = [];
    const pages = clients.map((client, i) => ({
      url: client.url,
      postMessage: (message: { type: string; url: string }, [port]: MessagePort[]) => {
        actions.push(message.type + i);
        const answer = message.type === 'ac-push-match' ? client.match : client.deliver ?? client.match;
        if (answer !== undefined) port.postMessage(answer && message.url === target);
        port.close();
      },
      focus: async () => { actions.push('focus' + i); },
      navigate: async () => { actions.push('replaced' + i); },
    }));
    const fake = {
      location: { origin },
      clients: { matchAll: async () => pages, openWindow: async (to: string) => { actions.push(to); } },
      addEventListener: (type: string, callback: (event: any) => void) => { handlers[type] = callback; },
    };
    new Function('self', code)(fake);
    function dispatch(url: string) {
      let waiting: Promise<unknown> | undefined;
      handlers.notificationclick({ notification: { data: { url }, close() {} }, waitUntil(promise: Promise<unknown>) { waiting = promise; } });
      return waiting;
    }
    const first = dispatch(url);
    if (overtake) await dispatch(other);
    await first;
    return actions;
  }
  expect(await click([])).toEqual([target]);
  expect(await click([], 'https://evil.test/agent-company/')).toEqual([origin + '/agent-company/']);
  expect(await click([{ url: 'https://evil.test/agent-company/' }])).toEqual([target]);
  expect(await click([{ url: target, match: false }, { url: other, match: true }])).toEqual(['ac-push-match0', 'ac-push-match1', 'ac-push-open1', 'focus1']);
  expect(await click([{ url: target, match: true }], target, true)).toEqual(['ac-push-match0', 'ac-push-match0', other]);
  expect(await click([{ url: target }])).toEqual(['ac-push-match0', target]);
  expect(await click([{ url: other, match: false }])).toEqual(['ac-push-match0', target]);
  expect(await click([{ url: target, match: true, deliver: false }])).toEqual(['ac-push-match0', 'ac-push-open0', target]);
  // The first page can accept delivery before acknowledging it. A later click must
  // still be the only one that focuses or opens a target after that acknowledgement.
  const handlers: Record<string, (event: any) => void> = {}, actions: string[] = [];
  let release!: () => void, delivered!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  const sent = new Promise<void>(resolve => { delivered = resolve; });
  const page = { url: target, postMessage: (message: { type: string; url: string }, [port]: MessagePort[]) => {
    if (message.type === 'ac-push-open') { delivered(); void pending.then(() => { port.postMessage(true); port.close(); }); }
    else { port.postMessage(message.url === target); port.close(); }
  }, focus: async () => { actions.push('focus old'); } };
  new Function('self', code)({ location: { origin }, clients: { matchAll: async () => [page], openWindow: async (url: string) => { actions.push(url); } }, addEventListener: (type: string, callback: (event: any) => void) => { handlers[type] = callback; } });
  const fire = (url: string) => new Promise<void>(resolve => handlers.notificationclick({ notification: { data: { url }, close() {} }, waitUntil: (work: Promise<unknown>) => { void work.then(() => resolve()); } }));
  const older = fire(target);
  await sent;
  await fire(other);
  release();
  await older;
  expect(actions).toEqual([other]);
});

test('level 0 offers enrollment before the first decision and preserves existing subscriptions, routes and opt-outs', async ({ page }, info) => {
  const f = new Fixture();
  const writes: unknown[] = [];
  let stored = { route: 'off', registered: false, decisions: true, comments: false };
  let eligible = 0;
  let retrying = 0;
  let vapid = 'AQID';
  let first = true;
  let legacy = false;
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 844 });
    await pushBrowser(page);
    await page.route('**/api/state*', async route => {
      const response = await route.fetch();
      if (response.status() !== 200) return route.fulfill({ response });
      const json = await response.json();
      if (eligible) json.push_decisions = eligible;
      if (legacy) delete json.push_decisions;
      if (!first) json.push_delivery = { rejected: 3, uncertain: 1, retrying, uncertainExpired: 0, dropped: 0, captureFailed: 0 };
      await route.fulfill({ response, json });
    });
    await page.route('**/api/push/vapid', route => route.fulfill({ json: { publicKey: vapid } }));
    await page.route('**/api/push/settings/*', async route => {
      if (route.request().method() === 'GET') {
        if (!eligible) return route.continue();
        return route.fulfill({ json: legacy ? { ...stored, registered: undefined } : stored });
      }
      writes.push(route.request().postDataJSON());
      if (!first && !eligible) return route.continue();
      stored = { ...stored, registered: true, route: 'ac' };
      await route.fulfill({ json: stored });
    });
    await page.addInitScript(() => {
      Object.defineProperty(navigator, 'userAgent', { value: 'iPhone' });
      Object.defineProperty(navigator, 'standalone', { value: !!sessionStorage.getItem('standalone') });
    });
    await f.connect(page);
    // Enrollment belongs to the Decisions section, not to the request field's attachment controls.
    const area = page.locator('main.workspace').getByRole('region', { name: 'Decisions waiting for you', exact: true });
    const button = area.getByRole('button', { name: 'Enable decision alerts on this device' });
    await expect(area).toContainText('No device has decision alerts enabled');
    await expect(area).toContainText('Add this page to your Home Screen');
    await expect(button).toHaveCount(0);
    await page.evaluate(() => sessionStorage.setItem('standalone', 'yes'));
    await page.reload();
    await expect(button).toBeInViewport({ ratio: 1 });
    await page.screenshot({ path: info.outputPath('empty-390.png') });
    await button.click();
    await expect(area).toContainText('set up for future decisions');
    expect(writes).toHaveLength(1);
    eligible = 1;
    for (let i = 1; i <= 3; i++) {
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'A matter to decide.', session: 'fixture-codex' })).result.thread;
      if (i === 1) await f.enroll();
      await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which action first? ' + i, options: ['Observe', 'Repair'], respondent: 'commander', affects: [], supersedes: null });
      if (i === 1) {
        await expect(area.locator('[data-decision]')).toHaveCount(1);
        await expect(button).toHaveCount(0);
        await expect(area).not.toContainText('No device has decision alerts enabled');
        await page.screenshot({ path: info.outputPath('first-390.png') });
      }
    }
    first = false;
    eligible = 0;
    retrying = 7;
    await page.evaluate(() => localStorage.removeItem('ac.push.device'));
    await page.reload();
    await expect(area).toContainText('No device has decision alerts enabled');
    await expect(area.locator('[data-decision]')).toHaveCount(3);
    await expect(button).toBeInViewport({ ratio: 1 });
    await page.screenshot({ path: info.outputPath('enroll-390.png') });
    vapid = 'BAUG';
    await button.click();
    await expect(area.getByRole('alert')).toContainText('different subscription');
    expect(await page.evaluate(() => 'oldUnsubscribed' in window)).toBe(false);
    expect(writes).toHaveLength(1);
    vapid = 'AQID';
    // Another tab opts out after the offer was rendered.
    const id = await page.evaluate(() => localStorage.getItem('ac.push.device'));
    const settings = `${f.origin}/agent-company/api/push/settings/${id}`;
    const headers = { authorization: `Bearer ${f.token}` };
    const off = { route: 'off', decisions: false, comments: false };
    expect((await page.request.put(settings, { headers, data: off })).ok()).toBe(true);
    await button.click();
    await expect(area.getByRole('alert')).toContainText('already has notification settings');
    expect(await (await page.request.get(settings, { headers })).json()).toMatchObject({ ...off, registered: true });
    await page.evaluate(() => localStorage.removeItem('ac.push.device'));
    eligible = 1;
    stored = { route: 'off', registered: false, decisions: true, comments: false };
    await page.reload();
    await expect(area).toContainText('7 retrying · 1 unconfirmed');
    await expect(area).toContainText('Workspace alert history · 3 rejected');
    await expect(area).not.toContainText('No device');
    await button.click();
    await expect(area).toContainText('set up for future decisions');
    expect(writes).toHaveLength(3);
    expect(writes[2]).toMatchObject({ route: 'ac', registerOnly: true, comments: false, decisions: true, subscription: { endpoint: 'https://push.test/ac' } });
    retrying = 0;
    for (const route of ['overlord', 'off', 'ac']) {
      stored = { ...stored, route, decisions: route !== 'ac' };
      const checked = page.waitForResponse('**/api/push/settings/*');
      await page.reload();
      await checked;
      await expect(area).toContainText('1 unconfirmed');
      await expect(area).not.toContainText('retrying');
      await expect(button).toHaveCount(0);
    }
    stored = { ...stored, registered: true, decisions: true, route: 'ac' };
    await page.reload();
    await expect(area).toContainText('Re-enroll in Settings');
    stored = { ...stored, registered: false, decisions: true, route: 'off' };
    legacy = true;
    await page.reload();
    await expect(area).toContainText('Workspace decision alert status is unknown');
    await expect(button).toHaveCount(0);
    legacy = false;
    await page.evaluate(() => sessionStorage.setItem('testPermission', 'denied'));
    await page.reload();
    await expect(area).toContainText('Allow notifications in your browser settings');
    await expect(button).toHaveCount(0);
    expect(writes).toHaveLength(3);
  } finally { await f.closeRouted(page); }
});

test('a failed later check keeps the last answer without a notice, but not over alerts blocked here', async ({ page }) => {
  const f = new Fixture();
  let stored = { route: 'off', registered: false, decisions: true, comments: false };
  let failed = 0, broken = false;
  try {
    await f.start();
    await pushBrowser(page);
    await page.route('**/api/push/vapid', route => route.fulfill({ json: { publicKey: 'AQID' } }));
    await page.route('**/api/push/settings/*', route => {
      if (broken) { failed++; return route.abort(); }
      if (route.request().method() !== 'GET') stored = { ...stored, registered: true, route: 'ac' };
      return route.fulfill({ json: stored });
    });
    await f.connect(page);
    const area = page.locator('main.workspace').getByRole('region', { name: 'Decisions waiting for you', exact: true });
    await area.getByRole('button', { name: 'Enable decision alerts on this device' }).click();
    await expect(area).toContainText('set up for future decisions');
    broken = true;
    await page.evaluate(() => sessionStorage.setItem('testPermission', 'denied'));
    await expect.poll(async () => { await page.evaluate(() => window.dispatchEvent(new Event('focus'))); return failed; }).toBeGreaterThan(1);
    await expect(area).toContainText('Allow notifications in your browser settings');
    await expect(area).not.toContainText('set up for future decisions');
    await expect(area).not.toContainText('Could not check decision alerts');
  } finally { await f.closeRouted(page); }
});

async function pushPath(f: Fixture, thread: string) {
  const view = await f.state();
  const board = view.boards.list.find(b => b.threads.includes(thread));
  return '/agent-company/' + [...(board?.repository ? [board.repository] : []), board?.key ?? 'other', thread].map(encodeURIComponent).join('/');
}


test('a notification click cancels a pending push preparation even while client enumeration is pending', async () => {
  const code = await readFile('static/sw.js', 'utf8');
  const origin = 'https://ac.test';
  const target = origin + '/agent-company/ac/mission:test/thread';
  const actions: string[] = [];
  const handlers: Record<string, (event: any) => void> = {};
  const page = { url: target, postMessage: (message: { type: string; url: string }, [port]: MessagePort[]) => { actions.push(message.type); port.postMessage(true); port.close(); }, focus: async () => { actions.push('focus'); } };
  let release!: (clients: unknown[]) => void, calls = 0;
  const fake = {
    location: { origin },
    clients: {
      matchAll: () => { calls++; return calls === 1 ? new Promise(resolve => { release = resolve; }) : Promise.resolve([page]); },
      openWindow: async (to: string) => { actions.push('window:' + to); },
    },
    registration: { showNotification: async () => { actions.push('shown'); } },
    addEventListener: (type: string, callback: (event: any) => void) => { handlers[type] = callback; },
  };
  new Function('self', code)(fake);
  let pushDone: Promise<unknown> | undefined, clickDone: Promise<unknown> | undefined;
  handlers.push({ data: { json: () => ({ title: 'Decision', body: 'Choose one', url: target }) }, waitUntil: (work: Promise<unknown>) => { pushDone = work; } });
  await new Promise(resolve => setTimeout(resolve, 90));
  handlers.notificationclick({ notification: { data: { url: target }, close() {} }, waitUntil: (work: Promise<unknown>) => { clickDone = work; } });
  release([page]);
  await Promise.all([pushDone, clickDone]);
  expect(actions).not.toContain('ac-push-prepare');
  expect(actions).toContain('ac-push-open');
  expect(actions).toContain('focus');
});

test('worker shows a push notification and silently prepares only workspace pages', async () => {
  const code = await readFile('static/sw.js', 'utf8');
  const origin = 'https://ac.test';
  const target = origin + '/agent-company/ac/mission:test/thread';
  const actions: string[] = [];
  const handlers: Record<string, (event: any) => void> = {};
  const clients = [
    { url: `https://other.test/agent-company/ac/mission:test/thread`, postMessage: () => { actions.push('foreign'); } },
    { url: origin + '/elsewhere', postMessage: () => { actions.push('outside'); } },
    { url: origin + '/agent-company/other', postMessage: (message: { type: string; url: string }, [port]: MessagePort[]) => { actions.push(message.type + ':' + message.url); port.postMessage(true); port.close(); } },
  ];
  const shown: any[] = [];
  const fake = {
    location: { origin },
    clients: { matchAll: async () => clients, openWindow: async (to: string) => actions.push('window:' + to) },
    registration: { showNotification: async (title: string, options: any) => { shown.push({ title, ...options }); actions.push('shown'); } },
    addEventListener: (type: string, callback: (event: any) => void) => { handlers[type] = callback; },
  };
  new Function('self', code)(fake);
  let waiting: Promise<unknown> | undefined;
  handlers.push({ data: { json: () => ({ title: 'Decision', body: 'Choose one', url: target, tag: 'ac-test' }) }, waitUntil: (work: Promise<unknown>) => { waiting = work; } });
  await waiting;
  expect(shown).toEqual([{ title: 'Decision', body: 'Choose one', tag: 'ac-test', data: { url: target } }]);
  expect(actions).toContain('ac-push-prepare:' + target);
  expect(actions).toContain('shown');
  expect(actions.some(action => action === 'foreign' || action === 'outside' || action.startsWith('window:'))).toBe(false);
  expect(actions[0]).toBe('shown');
  // An unsafe target is normalized to the workspace before preparing pages.
  actions.length = 0; shown.length = 0;
  handlers.push({ data: { json: () => ({ url: 'https://evil.test/agent-company/x' }) }, waitUntil: (work: Promise<unknown>) => { waiting = work; } });
  await waiting;
  expect(shown[0].data.url).toBe(origin + '/agent-company/');
  expect(actions).toContain('ac-push-prepare:' + origin + '/agent-company/');
});

const pushPhone = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true } as const;

test.describe('push notification open', () => {
  test.use(pushPhone);

  test('a deep link holds a skeleton until the target conversation is on screen', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Push target', session: 'fixture-codex' })).result.thread as string;
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Latest comment from push' });
      const path = await pushPath(f, thread);
      await f.connect(page);
      const held = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => { await held.promise; await route.continue(); });
      await page.goto(f.origin + path);
      const skeleton = page.locator('[data-notice="workspace-target-loading"]');
      await expect(skeleton).toBeVisible();
      await expect(page.getByRole('region', { name: /whiteboard/, exact: false })).toHaveCount(0);
      await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toHaveCount(0);
      await info.attach('push-deep-link-skeleton', { body: await captureShot(page, info, 'push-deep-link-skeleton-390'), contentType: 'image/png' });
      await page.evaluate(() => {
        const seen: { skeleton: boolean; target: boolean }[] = [];
        (window as unknown as { __pushSeen: typeof seen }).__pushSeen = seen;
        const target = 'Latest comment from push';
        const record = () => {
          const skeleton = !!document.querySelector('[data-notice="workspace-target-loading"]');
          const pane = document.querySelector('[aria-label="Selected conversation"]');
          seen.push({ skeleton, target: !!pane && (pane.textContent ?? '').includes(target) });
        };
        new MutationObserver(record).observe(document.body, { childList: true, subtree: true, attributes: true, characterData: true });
      });
      held.resolve();
      await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toContainText('Latest comment from push');
      await expect(skeleton).toHaveCount(0);
      const seen = await page.evaluate(() => (window as unknown as { __pushSeen: { skeleton: boolean; target: boolean }[] }).__pushSeen);
      const hiddenStates = seen.filter(state => !state.skeleton);
      expect(hiddenStates.length, 'the board rendered after the skeleton').toBeGreaterThan(0);
      expect(hiddenStates.every(state => state.target), 'the target conversation appeared as the skeleton left').toBe(true);
      await info.attach('push-deep-link-target', { body: await captureShot(page, info, 'push-deep-link-target-390'), contentType: 'image/png' });
    } finally { await f.close(); }
  });

  test('a cold push deep link shows a skeleton while identity is read and leaves it for the key form without identity', async ({ page, browser }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Push target', session: 'fixture-codex' })).result.thread as string;
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Cold push target' });
      const path = await pushPath(f, thread);
      await page.route('**/api/identity', route => route.fulfill({ json: { credential: f.token } }));
      const held = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => { await held.promise; await route.continue(); });
      await page.goto(f.origin + path);
      const skeleton = page.locator('[data-notice="workspace-target-loading"]');
      await expect(skeleton).toBeVisible();
      await expect(page.getByLabel('Access key', { exact: true })).toHaveCount(0);
      await info.attach('push-cold-skeleton', { body: await captureShot(page, info, 'push-cold-skeleton-390'), contentType: 'image/png' });
      held.resolve();
      await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toContainText('Cold push target');
      await expect(skeleton).toHaveCount(0);
      const anonymous = await browser.newContext(pushPhone);
      const login = await anonymous.newPage();
      try {
        await login.route('**/api/identity', route => route.fulfill({ status: 404, json: { error: 'No commander identity accompanies this request.' } }));
        await login.goto(f.origin + path);
        await expect(login.getByLabel('Access key', { exact: true })).toBeVisible();
        await expect(login.locator('[data-notice="workspace-target-loading"]')).toHaveCount(0);
      } finally { await anonymous.close(); }
    } finally { await f.close(); }
  });

  test('a push click on an open conversation keeps it focused and editable while the latest content arrives', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Push target', session: 'fixture-codex' })).result.thread as string;
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Old message' });
      const path = await pushPath(f, thread);
      const url = f.origin + path;
      await f.connect(page);
      await page.goto(url);
      const pane = page.locator('[aria-label="Selected conversation"]');
      await expect(pane).toContainText('Old message');
      const composer = pane.locator('form[aria-label="Message composer"]');
      await composer.getByLabel('Message', { exact: true }).fill('Keep this written message');
      await composer.getByRole('button', { name: 'Write', exact: true }).click();
      const written = composer.getByRole('group', { name: 'Written message', exact: true });
      await written.getByRole('button', { name: 'Edit', exact: true }).click();
      const edit = composer.getByLabel('Edit written message', { exact: true });
      await edit.fill('Unsaved edit that must survive');
      await expect(edit).toBeFocused();
      await expect(page).toHaveURL(url);
      expect(await page.evaluate(() => typeof navigator.serviceWorker?.dispatchEvent)).toBe('function');
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'New message from push' });
      const held = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => { await held.promise; await route.continue(); });
      await page.evaluate(target => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type: 'ac-push-open', url: target } })), url);
      const status = page.locator('[data-notice="workspace-target-updating"]');
      const frame = page.locator('.frame');
      await expect(status).toBeVisible();
      await expect(status).toHaveCSS('pointer-events', 'none');
      await expect(frame).toBeVisible();
      await expect(frame).toHaveJSProperty('inert', false);
      await expect(pane).toHaveCount(1);
      await expect(edit).toHaveCount(1);
      await expect(pane).toContainText('Old message');
      await expect(edit).toHaveValue('Unsaved edit that must survive');
      await expect(edit).toBeFocused();
      await page.keyboard.press('End');
      await page.keyboard.type('!');
      await expect(edit).toHaveValue('Unsaved edit that must survive!');
      await info.attach('push-focus-updating', { body: await captureShot(page, info, 'push-focus-updating-390'), contentType: 'image/png' });
      held.resolve();
      await expect(pane).toContainText('New message from push');
      await expect(status).toHaveCount(0);
      await expect(frame).toBeVisible();
      await expect(frame).toHaveJSProperty('inert', false);
      await expect(edit).toHaveValue('Unsaved edit that must survive!');
      await expect(edit).toBeFocused();
      await expect(page).toHaveURL(url);
      await info.attach('push-focus-updated', { body: await captureShot(page, info, 'push-focus-updated-390'), contentType: 'image/png' });
      await page.unroute('**/api/state');

      const failed = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => { await failed.promise; await route.fulfill({ status: 503, json: { error: 'Temporarily unavailable' } }); });
      await page.evaluate(target => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type: 'ac-push-open', url: target } })), url);
      await expect(status).toBeVisible();
      await expect(frame).toBeVisible();
      await expect(frame).toHaveJSProperty('inert', false);
      await expect(edit).toHaveValue('Unsaved edit that must survive!');
      await expect(edit).toBeFocused();
      await page.keyboard.type('?');
      await expect(edit).toHaveValue('Unsaved edit that must survive!?');
      failed.resolve();
      await expect(status).toHaveCount(0);
      await expect(page.locator('[data-notice="workspace-disconnected"]')).toHaveCount(0);
      await expect(pane).toBeVisible();
      await expect(frame).toBeVisible();
      await expect(frame).toHaveJSProperty('inert', false);
      await expect(edit).toHaveValue('Unsaved edit that must survive!?');
      await expect(edit).toBeFocused();
      await expect(page).toHaveURL(url);
      await page.unroute('**/api/state');
    } finally { await f.close(); }
  });

  test('live tabs confirm their current conversation and keep a composition and attachment', async ({ page, context }) => {
    const f = new Fixture();
    const second = await context.newPage();
    try {
      await f.start();
      const a = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'First live target', session: 'fixture-codex' })).result.thread as string;
      const b = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Second live target', session: 'fixture-codex' })).result.thread as string;
      const pathA = await pushPath(f, a), pathB = await pushPath(f, b);
      await f.openAuthenticated(page, pathB, { 'overlord:vkb:lang': 'ko' });
      await expect(page.locator('[aria-label="Selected conversation"]')).toContainText('Second live target');
      await page.evaluate(() => { (window as any).__beforeNavigation = true; });
      await page.getByRole('button', { name: 'Close conversation' }).tap();
      await page.getByRole('button', { name: 'Open conversation: First live target' }).evaluate(button => (button as HTMLElement).click());
      await expect(page).toHaveURL(f.origin + pathA);
      expect(await page.evaluate(() => (window as any).__beforeNavigation)).toBe(true);
      await f.openAuthenticated(second, pathB, { 'overlord:vkb:lang': 'ko' });
      await expect(page.locator('[aria-label="Selected conversation"]')).toContainText('First live target');
      await expect(second.locator('[aria-label="Selected conversation"]')).toContainText('Second live target');
      const editor = page.getByRole('textbox', { name: 'Message', exact: true });
      const form = page.locator('form[aria-label="Message composer"]');
      await form.locator('input[type=file]').setInputFiles({ name: 'image.png', mimeType: 'image/png', buffer: await page.screenshot() });
      await expect(form.getByLabel('Remove attached image')).toBeVisible();
      await editor.tap();
      const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
      await keyboard.getByRole('button', { name: 'ㅎ', exact: true }).tap();
      await keyboard.getByRole('button', { name: 'ㅏ', exact: true }).tap();
      await expect(editor).toHaveValue('하');
      const ask = async (tab: Page, type: string, target: string) => tab.evaluate(({ type, target }) => new Promise<boolean>(resolve => {
        const channel = new MessageChannel();
        channel.port1.onmessage = e => { channel.port1.close(); resolve(e.data); };
        navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type, url: target }, ports: [channel.port2] }));
      }), { type, target });
      const urlA = f.origin + pathA, urlB = f.origin + pathB;
      expect(await ask(page, 'ac-push-match', urlA)).toBe(true);
      expect(await ask(second, 'ac-push-match', urlA)).toBe(false);
      expect(await ask(page, 'ac-push-match', urlB)).toBe(false);
      const last = urlA.lastIndexOf('/') + 1;
      const encoded = urlA.slice(0, last) + '%' + urlA.charCodeAt(last).toString(16) + urlA.slice(last + 1);
      expect(await ask(page, 'ac-push-match', encoded)).toBe(true);
      expect(await ask(page, 'ac-push-match', urlA + '%ZZ')).toBe(false);
      await f.apply('fixture-codex', { operation: 'comment', thread: a, body: 'Fresh target update' });
      const held = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => { await held.promise; await route.continue(); });
      expect(await ask(page, 'ac-push-open', urlA)).toBe(true);
      await expect(page.locator('[data-notice="workspace-target-updating"]')).toBeVisible();
      await expect(editor).toHaveValue('하');
      await expect(form.getByLabel('Remove attached image')).toBeVisible();
      held.resolve();
      await expect(page.locator('[aria-label="Selected conversation"]')).toContainText('Fresh target update');
      await expect(page.locator('[data-notice="workspace-target-updating"]')).toHaveCount(0);
      await expect(editor).toHaveValue('하');
      await expect(editor).toBeFocused();
      await expect(form.getByLabel('Remove attached image')).toBeVisible();
      await keyboard.getByRole('button', { name: 'ㄴ', exact: true }).tap();
      await expect(editor).toHaveValue('한');
      await expect(second.locator('[aria-label="Selected conversation"]')).toContainText('Second live target');
      await page.getByRole('button', { name: 'Open conversation: Second live target' }).evaluate(button => (button as HTMLElement).click());
      await expect(page).toHaveURL(urlB);
      expect(await ask(page, 'ac-push-open', urlA)).toBe(false);
      await expect(page.locator('[aria-label="Selected conversation"]')).toContainText('Second live target');
    } finally { await second.close(); await f.close(); }
  });

  test('a push prepares the matching open conversation silently, preserves composition/attachment/draft, and isolates failures', async ({ page, context }) => {
    await pauseClock(page);
    await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
    const f = new Fixture();
    const second = await context.newPage();
    await pauseClock(second);
    try {
      await f.start();
      const a = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Prepared target', session: 'fixture-codex' })).result.thread as string;
      const b = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Other target', session: 'fixture-codex' })).result.thread as string;
      await f.enroll();
      const oldDecision = (await f.apply('fixture-codex', { operation: 'question', thread: a, basis: (await f.thread(a)).basis, body: 'Old decision', options: ['A', 'B'], respondent: 'commander', affects: [], supersedes: null })).key as string;
      const pathA = await pushPath(f, a), pathB = await pushPath(f, b);
      await f.openAuthenticated(page, pathA, { 'overlord:vkb:lang': 'ko' });
      await expect(page.locator('[aria-label="Selected conversation"]')).toContainText('Old decision');
      await f.openAuthenticated(second, pathB, { 'overlord:vkb:lang': 'ko' });
      await expect(second.locator('[aria-label="Selected conversation"]')).toContainText('Other target');
      await page.evaluate(async () => { await navigator.serviceWorker.register('/agent-company/sw.js', { scope: '/agent-company/' }); await navigator.serviceWorker.ready; });
      const worker = context.serviceWorkers().find(w => w.url().endsWith('/sw.js'))!;
      expect(worker).toBeTruthy();
      const pane = page.locator('[aria-label="Selected conversation"]');
      const field = pane.getByRole('textbox', { name: 'Message', exact: true });
      const form = pane.locator('form[aria-label="Message composer"]');
      await field.fill('A');
      await field.tap();
      const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
      const key = (name: string) => keyboard.getByRole('button', { name, exact: true });
      await key('ㅎ').tap();
      await key('ㅏ').tap();
      await expect(field).toHaveValue('A하');
      expect(await field.evaluate(el => el === document.activeElement)).toBe(true);
      await form.locator('input[type=file]').setInputFiles({ name: 'image.png', mimeType: 'image/png', buffer: await page.screenshot() });
      await expect(form.getByLabel('Remove attached image')).toBeVisible();
      const storage = 'ac.compose.thread.' + a;
      await page.clock.fastForward(500);
      const draft = () => page.evaluate(k => JSON.parse(localStorage.getItem(k) ?? '{}'), storage);
      const beforeDraft = await draft();
      expect(beforeDraft.body).toBe('A하');
      expect(beforeDraft.images).toHaveLength(1);
      const imageId = beforeDraft.images[0].id;
      const beforeNode = await field.elementHandle();
      let secondReads = 0;
      second.on('request', request => { if (request.url().endsWith('/api/state')) secondReads++; });
      const held = Promise.withResolvers<void>();
      let prepareReads = 0;
      await page.route('**/api/state', async route => { prepareReads++; await held.promise; await route.continue(); });
      await f.apply('fixture-codex', { operation: 'question', thread: a, basis: (await f.thread(a)).basis, body: 'Prepared decision marker', options: ['Now', 'Later'], respondent: 'commander', affects: [], supersedes: oldDecision });
      await worker.evaluate(async ({ url, body }) => {
        await new Promise<void>(resolve => {
          const event = new Event('push');
          Object.defineProperties(event, { data: { value: { json: () => ({ title: 'Agent Company', body, url, tag: 'ac-' + body }) } }, waitUntil: { value: (p: Promise<unknown>) => { void Promise.resolve(p).then(() => resolve(), () => resolve()); } } });
          self.dispatchEvent(event);
        });
      }, { url: f.origin + pathA, body: 'Prepared decision marker' });
      await expect.poll(() => prepareReads).toBe(1);
      await expect(page.locator('[data-notice="workspace-target-updating"]')).toHaveCount(0);
      await expect(page.locator('[data-notice="workspace-target-loading"]')).toHaveCount(0);
      await expect(keyboard).toBeVisible();
      expect(secondReads).toBe(0);
      await expect(field).toHaveValue('A하');
      held.resolve();
      await expect(pane).toContainText('Prepared decision marker');
      expect(await beforeNode!.evaluate(el => el === document.activeElement && el.isConnected)).toBe(true);
      expect(await field.inputValue()).toBe('A하');
      await key('ㄴ').tap();
      await expect(field).toHaveValue('A한');
      await key('ㄱ').tap();
      await expect(field).toHaveValue('A한ㄱ');
      await page.clock.fastForward(500);
      const afterDraft = await draft();
      expect(afterDraft.body).toBe('A한ㄱ');
      expect(afterDraft.images[0].id).toBe(imageId);
      expect(secondReads).toBe(0);
      await page.unroute('**/api/state');
      // A silent prepare failure keeps the composer editable and does not disable actions or claim disconnection.
      await page.route('**/api/state', route => route.fulfill({ status: 503, json: { error: 'Unavailable' } }));
      const failed = page.waitForResponse(r => r.url().endsWith('/api/state') && r.status() === 503);
      await worker.evaluate(async ({ url, body }) => {
        await new Promise<void>(resolve => {
          const event = new Event('push');
          Object.defineProperties(event, { data: { value: { json: () => ({ title: 'Agent Company', body, url, tag: 'ac-fail' }) } }, waitUntil: { value: (p: Promise<unknown>) => { void Promise.resolve(p).then(() => resolve(), () => resolve()); } } });
          self.dispatchEvent(event);
        });
      }, { url: f.origin + pathA, body: 'Prepared decision marker' });
      await failed;
      await new Promise(resolve => setTimeout(resolve, 50));
      await expect.poll(() => form.getByRole('button', { name: /^Send/, exact: false }).isEnabled()).toBe(true);
      await expect(form.getByRole('button', { name: 'Attach an image', exact: true })).toBeEnabled();
      await expect(field).toBeFocused();
      await new Promise(resolve => setTimeout(resolve, 100));
      await expect(page.locator('[data-notice="workspace-disconnected"]')).toHaveCount(0);
      await expect(pane).toContainText('Prepared decision marker');
      await page.unroute('**/api/state');
    } finally { await second.close(); await f.close(); }
  });

  test('a confirmation requested during a held prepare stays authoritative', async ({ page }) => {
    await pauseClock(page);
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Confirmation target', session: 'fixture-codex' })).result.thread as string;
      const path = await pushPath(f, thread);
      await f.openAuthenticated(page, path);
      const pane = page.locator('[aria-label="Selected conversation"]');
      await expect(pane).toContainText('Confirmation target');
      await page.evaluate(async () => { await navigator.serviceWorker.register('/agent-company/sw.js', { scope: '/agent-company/' }); await navigator.serviceWorker.ready; });
      const old = await f.state();
      const held = Promise.withResolvers<void>();
      let reads = 0;
      await page.route('**/api/state', async route => {
        reads++;
        if (reads === 1) { await held.promise; await route.fulfill({ json: old, headers: { ETag: '"old"' } }); }
        else await route.fulfill({ status: 503, json: { error: 'Unavailable' } });
      });
      await page.evaluate(target => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type: 'ac-push-prepare', url: target } })), f.origin + path);
      await expect.poll(() => reads).toBe(1);
      const field = pane.getByRole('textbox', { name: 'Message', exact: true });
      await field.fill('Confirm during prepare');
      await page.clock.runFor(600); // The input rests half a second before a press sends.
      const sent = page.waitForResponse(response => response.url().endsWith('/api/commands') && response.request().method() === 'POST');
      await pane.getByRole('button', { name: 'Send', exact: true }).click();
      await sent;
      held.resolve();
      await expect.poll(() => reads).toBe(2);
      await page.clock.runFor(12_000);
      await expect(pane.locator('form[aria-label="Message composer"]').getByRole('button', { name: 'Attach an image', exact: true })).toBeDisabled();
      await page.unroute('**/api/state');
    } finally { await f.close(); }
  });

  test('a rejected key seen by a speculative prepare blocks sending while identity recovery is held', async ({ page }) => {
    await pauseClock(page);
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Rejected prepare target', session: 'fixture-codex' })).result.thread as string;
      const path = await pushPath(f, thread);
      await f.openAuthenticated(page, path);
      const pane = page.locator('[aria-label="Selected conversation"]');
      await expect(pane).toContainText('Rejected prepare target');
      await page.evaluate(async () => { await navigator.serviceWorker.register('/agent-company/sw.js', { scope: '/agent-company/' }); await navigator.serviceWorker.ready; });
      const posts: string[] = [];
      page.on('request', request => { if (request.url().endsWith('/api/commands') && request.method() === 'POST') posts.push(request.headers().authorization ?? ''); });
      const identity = Promise.withResolvers<void>();
      let asked = 0;
      await page.route('**/api/identity', async route => { asked++; await identity.promise; await route.fulfill({ status: 404, json: { error: 'No commander identity accompanies this request.' } }); });
      await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }));
      await page.evaluate(target => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type: 'ac-push-prepare', url: target } })), f.origin + path);
      await expect.poll(() => asked).toBe(1);
      const form = pane.locator('form[aria-label="Message composer"]');
      await expect(form.getByRole('button', { name: 'Attach an image', exact: true })).toBeDisabled();
      await pane.getByRole('textbox', { name: 'Message', exact: true }).fill('Typed while identity is held');
      await expect(form.getByRole('button', { name: /^Send/ })).toBeDisabled();
      expect(posts, 'a command was posted while the key was rejected').toEqual([]);
      identity.resolve();
      await expect(page.getByLabel(/access key/i).first()).toBeVisible();
      expect(posts).toEqual([]);
      await page.unroute('**/api/state'); await page.unroute('**/api/identity');
    } finally { await f.close(); }
  });

  test('a completed prepare still lets a later click load a newer decision', async ({ page, context }) => {
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Newer decision target', session: 'fixture-codex' })).result.thread as string;
      await f.enroll();
      let questionKey = (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Old decision', options: ['A'], respondent: 'commander', affects: [], supersedes: null })).key as string;
      const path = await pushPath(f, thread);
      await f.openAuthenticated(page, path);
      const pane = page.locator('[aria-label="Selected conversation"]');
      await expect(pane).toContainText('Old decision');
      await page.evaluate(async () => { await navigator.serviceWorker.register('/agent-company/sw.js', { scope: '/agent-company/' }); await navigator.serviceWorker.ready; });
      const worker = context.serviceWorkers().find(w => w.url().endsWith('/sw.js'))!;
      const prepared = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Prepared decision', options: ['A'], respondent: 'commander', affects: [], supersedes: questionKey });
      questionKey = prepared.key;
      await worker.evaluate(async ({ url, body }) => {
        await new Promise<void>(resolve => {
          const event = new Event('push');
          Object.defineProperties(event, { data: { value: { json: () => ({ title: 'Agent Company', body, url, tag: 'ac-' + body }) } }, waitUntil: { value: (p: Promise<unknown>) => { void Promise.resolve(p).then(() => resolve(), () => resolve()); } } });
          self.dispatchEvent(event);
        });
      }, { url: f.origin + path, body: 'Prepared decision' });
      await expect(pane).toContainText('Prepared decision');
      await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Newer decision after prepare', options: ['A'], respondent: 'commander', affects: [], supersedes: questionKey });
      const held = Promise.withResolvers<void>();
      let reads = 0;
      await page.route('**/api/state', async route => { reads++; await held.promise; await route.continue(); });
      await worker.evaluate(({ url }) => {
        const event = new Event('notificationclick');
        Object.defineProperties(event, { notification: { value: { data: { url }, close() {} } }, waitUntil: { value: () => {} } });
        self.dispatchEvent(event);
      }, { url: f.origin + path });
      await expect.poll(() => reads).toBe(1);
      await expect(pane).toContainText('Prepared decision');
      held.resolve();
      await expect(pane).toContainText('Newer decision after prepare');
      await expect(page.locator('[data-notice="workspace-target-updating"]')).toHaveCount(0);
      await page.unroute('**/api/state');
    } finally { await f.close(); }
  });

  test('a slow older state response cannot replace fresh push content or live Hangul composition', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Push target', session: 'fixture-codex' })).result.thread as string;
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Old message' });
      const path = await pushPath(f, thread);
      const url = f.origin + path;
      await f.connect(page);
      await page.goto(url);
      const pane = page.locator('[aria-label="Selected conversation"]');
      await expect(pane).toContainText('Old message');
      const old = await (await fetch(`${f.origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${f.token}`, 'AC-View': 'board' } })).json();
      const field = pane.getByRole('textbox', { name: 'Message', exact: true });
      await field.tap();
      const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
      const key = (name: string) => keyboard.getByRole('button', { name, exact: true });
      await key('ㅎ').tap();
      await key('ㅏ').tap();
      await expect(field).toHaveValue('하');
      await expect(field).toBeFocused();
      const storage = 'ac.compose.thread.' + thread;
      await expect.poll(async () => page.evaluate(k => JSON.parse(localStorage.getItem(k) ?? '{}').body, storage)).toBe('하');
      await page.evaluate(oldState => {
        const native = window.fetch;
        const wait = new Promise<void>(resolve => { (window as any).__releaseOld = resolve; });
        (window as any).__oldStarted = false;
        window.fetch = async (input, init) => {
          if (String(input).endsWith('/api/state') && !(window as any).__oldStarted) {
            (window as any).__oldStarted = true;
            await wait;
            return new Response(JSON.stringify(oldState), { status: 200, headers: { 'Content-Type': 'application/json', ETag: '"old"' } });
          }
          return native(input, init);
        };
      }, old);
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await expect.poll(() => page.evaluate(() => (window as any).__oldStarted)).toBe(true);
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'New message from push' });
      const fresh = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => { await fresh.promise; await route.continue(); });
      await page.evaluate(target => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type: 'ac-push-open', url: target } })), url);
      await expect(page.locator('[data-notice="workspace-target-updating"]')).toBeVisible();
      fresh.resolve();
      await expect(pane).toContainText('New message from push');
      await expect(page.locator('[data-notice="workspace-target-updating"]')).toHaveCount(0);
      await expect(field).toHaveValue('하');
      await expect(field).toBeFocused();
      await key('ㄴ').tap();
      await expect(field).toHaveValue('한');
      await page.evaluate(() => (window as any).__releaseOld());
      await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
      await expect(pane).toContainText('New message from push');
      await expect(field).toHaveValue('한');
      await expect(field).toBeFocused();
      await key('ㄱ').tap();
      await expect(field).toHaveValue('한ㄱ');
      await expect.poll(async () => page.evaluate(k => JSON.parse(localStorage.getItem(k) ?? '{}').body, storage)).toBe('한ㄱ');
      await expect(page).toHaveURL(url);
    } finally { await f.close(); }
  });
});
