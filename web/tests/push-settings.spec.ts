import { expect, test, type Page } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { Fixture, pauseClock } from './workspace-fixture.ts';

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

const origin = 'https://ac.test', target = origin + '/agent-company/ac/mission:test/thread', other = origin + '/agent-company/other';

/** The service worker with stand-ins for the browser around it; each fired event resolves with the work it waits for. */
async function worker(matchAll: () => Promise<unknown[]>, actions: string[], shown: Record<string, unknown>[] = []) {
  const handlers: Record<string, (event: object) => void> = {};
  new Function('self', await readFile('static/sw.js', 'utf8'))({
    location: { origin },
    clients: { matchAll, openWindow: async (to: string) => { actions.push(to); } },
    registration: { showNotification: async (title: string, options: object) => { shown.push({ title, ...options }); actions.push('shown'); } },
    addEventListener: (type: string, callback: (event: object) => void) => { handlers[type] = callback; },
  });
  const fire = (type: string, event: object) => {
    let work: Promise<unknown> | undefined;
    handlers[type]!({ ...event, waitUntil: (promise: Promise<unknown>) => { work = promise; } });
    return work;
  };
  return {
    push: (data: object) => fire('push', { data: { json: () => data } }),
    click: (url: string) => fire('notificationclick', { notification: { data: { url }, close() {} } }),
  };
}

test('worker waits for the visible conversation instead of trusting the first document URL', async () => {
  async function click(clients: { url: string; match?: boolean; deliver?: boolean }[], url = target, overtake = false) {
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
    const sw = await worker(async () => pages, actions);
    const first = sw.click(url);
    if (overtake) await sw.click(other);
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
  const actions: string[] = [], pending = Promise.withResolvers<void>(), sent = Promise.withResolvers<void>();
  const page = { url: target, postMessage: (message: { type: string; url: string }, [port]: MessagePort[]) => {
    if (message.type === 'ac-push-open') { sent.resolve(); void pending.promise.then(() => { port.postMessage(true); port.close(); }); }
    else { port.postMessage(message.url === target); port.close(); }
  }, focus: async () => { actions.push('focus old'); } };
  const sw = await worker(async () => [page], actions);
  const older = sw.click(target);
  await sent.promise;
  await sw.click(other);
  pending.resolve();
  await older;
  expect(actions).toEqual([other]);
});

test('level 0 offers enrollment before the first decision and preserves existing subscriptions, routes and opt-outs, and a failed later check hides no blocked alerts', async ({ page }) => {
  const f = new Fixture();
  const writes: unknown[] = [];
  let stored = { route: 'off', registered: false, decisions: true, comments: false };
  let eligible = 0;
  let retrying = 0;
  let vapid = 'AQID';
  let first = true;
  let legacy = false;
  let failed = 0, broken = false;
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
      if (broken) { failed++; return route.abort(); }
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
    await button.click();
    await expect(area).toContainText('set up for future decisions');
    expect(writes).toHaveLength(1);
    broken = true;
    await page.evaluate(() => sessionStorage.setItem('testPermission', 'denied'));
    await expect.poll(async () => { await page.evaluate(() => window.dispatchEvent(new Event('focus'))); return failed; }).toBeGreaterThan(1);
    await expect(area).toContainText('Allow notifications in your browser settings');
    await expect(area).not.toContainText('set up for future decisions');
    await expect(area).not.toContainText('Could not check decision alerts');
    broken = false;
    await page.evaluate(() => sessionStorage.removeItem('testPermission'));
    eligible = 1;
    for (let i = 1; i <= 3; i++) {
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'A matter to decide.', session: 'fixture-codex' })).result.thread;
      if (i === 1) await f.enroll();
      await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which action first? ' + i, options: ['Observe', 'Repair'], respondent: 'commander', affects: [], supersedes: null });
      if (i === 1) {
        await expect(area.locator('[data-decision]')).toHaveCount(1);
        await expect(button).toHaveCount(0);
        await expect(area).not.toContainText('No device has decision alerts enabled');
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

async function pushPath(f: Fixture, thread: string) {
  const view = await f.state();
  const board = view.boards.list.find(b => b.threads.includes(thread));
  return '/agent-company/' + [...(board?.repository ? [board.repository] : []), board?.key ?? 'other', thread].map(encodeURIComponent).join('/');
}


test('a notification click cancels a pending push preparation even while client enumeration is pending', async () => {
  const actions: string[] = [], listed = Promise.withResolvers<unknown[]>();
  const page = { url: target, postMessage: (message: { type: string; url: string }, [port]: MessagePort[]) => { actions.push(message.type); port.postMessage(true); port.close(); }, focus: async () => { actions.push('focus'); } };
  let calls = 0;
  const sw = await worker(async () => ++calls === 1 ? listed.promise : [page], actions);
  const pushed = sw.push({ title: 'Decision', body: 'Choose one', url: target });
  await new Promise(resolve => setTimeout(resolve, 90));
  const clicked = sw.click(target);
  listed.resolve([page]);
  await Promise.all([pushed, clicked]);
  expect(actions).not.toContain('ac-push-prepare');
  expect(actions).toContain('ac-push-open');
  expect(actions).toContain('focus');
});

test('worker shows a push notification and silently prepares only workspace pages', async () => {
  const actions: string[] = [], shown: Record<string, unknown>[] = [];
  const sw = await worker(async () => [
    { url: `https://other.test/agent-company/ac/mission:test/thread`, postMessage: () => { actions.push('foreign'); } },
    { url: origin + '/elsewhere', postMessage: () => { actions.push('outside'); } },
    { url: other, postMessage: (message: { type: string; url: string }, [port]: MessagePort[]) => { actions.push(message.type + ':' + message.url); port.postMessage(true); port.close(); } },
  ], actions, shown);
  await sw.push({ title: 'Decision', body: 'Choose one', url: target, tag: 'ac-test' });
  expect(shown).toEqual([{ title: 'Decision', body: 'Choose one', tag: 'ac-test', data: { url: target } }]);
  expect(actions).toEqual(['shown', 'ac-push-prepare:' + target]);
  // An unsafe target is normalized to the workspace before preparing pages.
  actions.length = 0; shown.length = 0;
  await sw.push({ url: 'https://evil.test/agent-company/x' });
  expect(shown[0]!.data).toEqual({ url: origin + '/agent-company/' });
  expect(actions).toContain('ac-push-prepare:' + origin + '/agent-company/');
});

const pushPhone = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true } as const;

test.describe('push notification open', () => {
  test.use(pushPhone);

  const selected = (page: Page) => page.locator('[aria-label="Selected conversation"]');
  const updating = (page: Page) => page.locator('[data-notice="workspace-target-updating"]');
  const discuss = async (f: Fixture, body: string) => {
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
    return { thread, path: await pushPath(f, thread) };
  };
  const comment = (f: Fixture, thread: string, body: string) => f.apply('fixture-codex', { operation: 'comment', thread, body });
  const ask = async (f: Fixture, thread: string, body: string, supersedes: string | null = null) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options: ['Now', 'Later'], respondent: 'commander', affects: [], supersedes })).key as string;
  const tell = (page: Page, type: string, url: string) => page.evaluate(({ type, url }) => { navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type, url } })); }, { type, url });
  const register = (page: Page) => page.evaluate(async () => { await navigator.serviceWorker.register('/agent-company/sw.js', { scope: '/agent-company/' }); await navigator.serviceWorker.ready; });
  async function hold(page: Page) {
    const held = Promise.withResolvers<void>();
    let reads = 0;
    await page.route('**/api/state', async route => { reads++; await held.promise; await route.continue(); });
    return { release: held.resolve, reads: () => reads };
  }

  test('a deep link holds a skeleton until the target conversation is on screen, with a key, by identity or without either', async ({ page, browser }) => {
    const f = new Fixture(), cold = await browser.newContext(pushPhone), anonymous = await browser.newContext(pushPhone);
    try {
      await f.start();
      const { thread, path } = await discuss(f, 'Push target');
      await comment(f, thread, 'Latest comment from push');
      const loading = (page: Page) => page.locator('[data-notice="workspace-target-loading"]');
      await f.connect(page);
      const byIdentity = await cold.newPage();
      await byIdentity.route('**/api/identity', route => route.fulfill({ json: { credential: f.token } }));
      for (const tab of [page, byIdentity]) {
        const board = await hold(tab);
        await tab.goto(f.origin + path);
        await expect(loading(tab)).toBeVisible();
        await expect(tab.getByLabel('Access key', { exact: true })).toHaveCount(0);
        await expect(tab.getByRole('region', { name: /whiteboard/, exact: false })).toHaveCount(0);
        await expect(selected(tab)).toHaveCount(0);
        await tab.evaluate(() => {
          const seen: { skeleton: boolean; target: boolean }[] = [];
          (window as unknown as { __pushSeen: typeof seen }).__pushSeen = seen;
          new MutationObserver(() => seen.push({
            skeleton: !!document.querySelector('[data-notice="workspace-target-loading"]'),
            target: !!document.querySelector('[aria-label="Selected conversation"]')?.textContent?.includes('Latest comment from push'),
          })).observe(document.body, { childList: true, subtree: true, attributes: true, characterData: true });
        });
        board.release();
        await expect(selected(tab)).toContainText('Latest comment from push');
        await expect(loading(tab)).toHaveCount(0);
        const seen = await tab.evaluate(() => (window as unknown as { __pushSeen: { skeleton: boolean; target: boolean }[] }).__pushSeen);
        const without = seen.filter(state => !state.skeleton);
        expect(without.length, 'the board rendered after the skeleton').toBeGreaterThan(0);
        expect(without.every(state => state.target), 'the target conversation appeared as the skeleton left').toBe(true);
      }
      const login = await anonymous.newPage();
      await login.route('**/api/identity', route => route.fulfill({ status: 404, json: { error: 'No commander identity accompanies this request.' } }));
      await login.goto(f.origin + path);
      await expect(login.getByLabel('Access key', { exact: true })).toBeVisible();
      await expect(loading(login)).toHaveCount(0);
    } finally { await cold.close(); await anonymous.close(); await f.close(); }
  });

  test('a push click on an open conversation keeps it focused and editable while the latest content arrives', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      const { thread, path } = await discuss(f, 'Push target'), url = f.origin + path;
      await comment(f, thread, 'Old message');
      await f.openAuthenticated(page, path);
      const pane = selected(page);
      await expect(pane).toContainText('Old message');
      const composer = pane.locator('form[aria-label="Message composer"]');
      await composer.getByLabel('Message', { exact: true }).fill('Keep this written message');
      await composer.getByRole('button', { name: 'Write', exact: true }).click();
      await composer.getByRole('group', { name: 'Written message', exact: true }).getByRole('button', { name: 'Edit', exact: true }).click();
      const edit = composer.getByLabel('Edit written message', { exact: true });
      const kept = async (words: string) => {
        await expect(page.locator('.frame')).toBeVisible();
        await expect(page.locator('.frame')).toHaveJSProperty('inert', false);
        await expect(pane).toHaveCount(1);
        await expect(edit).toHaveValue(words);
        await expect(edit).toBeFocused();
        await expect(page).toHaveURL(url);
      };
      await edit.fill('Unsaved edit that must survive');
      await comment(f, thread, 'New message from push');
      const board = await hold(page);
      await tell(page, 'ac-push-open', url);
      await expect(updating(page)).toBeVisible();
      await expect(updating(page)).toHaveCSS('pointer-events', 'none');
      await expect(pane).toContainText('Old message');
      await kept('Unsaved edit that must survive');
      await page.keyboard.press('End');
      await page.keyboard.type('!');
      board.release();
      await expect(pane).toContainText('New message from push');
      await expect(updating(page)).toHaveCount(0);
      await kept('Unsaved edit that must survive!');
      await page.unroute('**/api/state');

      const failed = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => { await failed.promise; await route.fulfill({ status: 503, json: { error: 'Temporarily unavailable' } }); });
      await tell(page, 'ac-push-open', url);
      await expect(updating(page)).toBeVisible();
      await kept('Unsaved edit that must survive!');
      await page.keyboard.type('?');
      failed.resolve();
      await expect(updating(page)).toHaveCount(0);
      await expect(page.locator('[data-notice="workspace-disconnected"]')).toHaveCount(0);
      await kept('Unsaved edit that must survive!?');
    } finally { await f.closeRouted(page); }
  });

  test('live tabs confirm their current conversation', async ({ page, context }) => {
    const f = new Fixture();
    const second = await context.newPage();
    try {
      await f.start();
      const a = await discuss(f, 'First live target'), b = await discuss(f, 'Second live target');
      await f.openAuthenticated(page, b.path);
      await expect(selected(page)).toContainText('Second live target');
      await page.evaluate(() => { (window as any).__beforeNavigation = true; });
      await page.getByRole('button', { name: 'Close conversation' }).tap();
      await page.getByRole('button', { name: 'Open conversation: First live target' }).evaluate(button => (button as HTMLElement).click());
      await expect(page).toHaveURL(f.origin + a.path);
      expect(await page.evaluate(() => (window as any).__beforeNavigation)).toBe(true);
      await f.openAuthenticated(second, b.path);
      await expect(selected(page)).toContainText('First live target');
      await expect(selected(second)).toContainText('Second live target');
      const answer = (tab: Page, type: string, target: string) => tab.evaluate(({ type, target }) => new Promise<boolean>(resolve => {
        const channel = new MessageChannel();
        channel.port1.onmessage = e => { channel.port1.close(); resolve(e.data); };
        navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type, url: target }, ports: [channel.port2] }));
      }), { type, target });
      const urlA = f.origin + a.path, urlB = f.origin + b.path;
      expect(await answer(page, 'ac-push-match', urlA)).toBe(true);
      expect(await answer(second, 'ac-push-match', urlA)).toBe(false);
      expect(await answer(page, 'ac-push-match', urlB)).toBe(false);
      const last = urlA.lastIndexOf('/') + 1;
      const encoded = urlA.slice(0, last) + '%' + urlA.charCodeAt(last).toString(16) + urlA.slice(last + 1);
      expect(await answer(page, 'ac-push-match', encoded)).toBe(true);
      expect(await answer(page, 'ac-push-match', urlA + '%ZZ')).toBe(false);
      expect(await answer(page, 'ac-push-open', urlA)).toBe(true);
      await page.getByRole('button', { name: 'Open conversation: Second live target' }).evaluate(button => (button as HTMLElement).click());
      await expect(page).toHaveURL(urlB);
      expect(await answer(page, 'ac-push-open', urlA)).toBe(false);
      await expect(selected(page)).toContainText('Second live target');
    } finally { await second.close(); await f.close(); }
  });

  test('a push prepares the matching open conversation silently, preserves composition/attachment/draft, isolates failures and leaves a later click to load what is newer', async ({ page, context }) => {
    await pauseClock(page);
    const f = new Fixture();
    const second = await context.newPage();
    await pauseClock(second);
    try {
      await f.start();
      const a = await discuss(f, 'Prepared target'), b = await discuss(f, 'Other target'), url = f.origin + a.path;
      await f.enroll();
      const oldDecision = await ask(f, a.thread, 'Old decision');
      await f.openAuthenticated(page, a.path, { 'overlord:vkb:lang': 'ko' });
      await expect(selected(page)).toContainText('Old decision');
      await f.openAuthenticated(second, b.path, { 'overlord:vkb:lang': 'ko' });
      await expect(selected(second)).toContainText('Other target');
      await register(page);
      const live = context.serviceWorkers().find(w => w.url().endsWith('/sw.js'))!;
      expect(live).toBeTruthy();
      const push = () => live.evaluate(url => new Promise<void>(resolve => {
        const event = new Event('push');
        Object.defineProperties(event, { data: { value: { json: () => ({ title: 'Agent Company', body: 'Prepared decision marker', url, tag: 'ac-test' }) } }, waitUntil: { value: (p: Promise<unknown>) => { void Promise.resolve(p).then(() => resolve(), () => resolve()); } } });
        self.dispatchEvent(event);
      }), url);
      const pane = selected(page);
      const field = pane.getByRole('textbox', { name: 'Message', exact: true });
      const form = pane.locator('form[aria-label="Message composer"]');
      await field.fill('A');
      await field.tap();
      const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
      const key = (name: string) => keyboard.getByRole('button', { name, exact: true });
      await key('ㅎ').tap();
      await key('ㅏ').tap();
      await expect(field).toHaveValue('A하');
      await form.locator('input[type=file]').setInputFiles({ name: 'image.png', mimeType: 'image/png', buffer: await page.screenshot() });
      await expect(form.getByLabel('Remove attached image')).toBeVisible();
      await page.clock.fastForward(500);
      const draft = () => page.evaluate(k => JSON.parse(localStorage.getItem(k) ?? '{}'), 'ac.compose.thread.' + a.thread);
      const beforeDraft = await draft();
      expect(beforeDraft.body).toBe('A하');
      expect(beforeDraft.images).toHaveLength(1);
      const beforeNode = await field.elementHandle();
      let secondReads = 0;
      second.on('request', request => { if (request.url().endsWith('/api/state')) secondReads++; });
      const prepare = await hold(page);
      const prepared = await ask(f, a.thread, 'Prepared decision marker', oldDecision);
      await push();
      await expect.poll(prepare.reads).toBe(1);
      await expect(updating(page)).toHaveCount(0);
      await expect(page.locator('[data-notice="workspace-target-loading"]')).toHaveCount(0);
      await expect(keyboard).toBeVisible();
      await expect(field).toHaveValue('A하');
      prepare.release();
      await expect(pane).toContainText('Prepared decision marker');
      expect(await beforeNode!.evaluate(el => el === document.activeElement && el.isConnected)).toBe(true);
      await key('ㄴ').tap();
      await expect(field).toHaveValue('A한');
      await key('ㄱ').tap();
      await expect(field).toHaveValue('A한ㄱ');
      await page.clock.fastForward(500);
      const afterDraft = await draft();
      expect(afterDraft.body).toBe('A한ㄱ');
      expect(afterDraft.images[0].id).toBe(beforeDraft.images[0].id);
      expect(secondReads).toBe(0);
      await page.unroute('**/api/state');
      // A silent prepare failure keeps the composer editable and does not disable actions or claim disconnection.
      await page.route('**/api/state', route => route.fulfill({ status: 503, json: { error: 'Unavailable' } }));
      const failed = page.waitForResponse(r => r.url().endsWith('/api/state') && r.status() === 503);
      await push();
      await failed;
      await page.waitForTimeout(150);
      await expect(form.getByRole('button', { name: /^Send/, exact: false })).toBeEnabled();
      await expect(form.getByRole('button', { name: 'Attach an image', exact: true })).toBeEnabled();
      await expect(field).toBeFocused();
      await expect(page.locator('[data-notice="workspace-disconnected"]')).toHaveCount(0);
      await expect(pane).toContainText('Prepared decision marker');
      await page.unroute('**/api/state');

      await ask(f, a.thread, 'Newer decision after prepare', prepared);
      const clicked = await hold(page);
      await live.evaluate(url => {
        const event = new Event('notificationclick');
        Object.defineProperties(event, { notification: { value: { data: { url }, close() {} } }, waitUntil: { value: () => {} } });
        self.dispatchEvent(event);
      }, url);
      await expect.poll(clicked.reads).toBe(1);
      await expect(pane).toContainText('Prepared decision marker');
      clicked.release();
      await expect(pane).toContainText('Newer decision after prepare');
      await expect(updating(page)).toHaveCount(0);
      await page.unroute('**/api/state');
    } finally { await second.close(); await f.close(); }
  });

  test('a confirmation requested during a held prepare stays authoritative', async ({ page }) => {
    await pauseClock(page);
    const f = new Fixture();
    try {
      await f.start();
      const { path } = await discuss(f, 'Confirmation target');
      await f.openAuthenticated(page, path);
      const pane = selected(page);
      await expect(pane).toContainText('Confirmation target');
      await register(page);
      const old = await f.state();
      const held = Promise.withResolvers<void>();
      let reads = 0;
      await page.route('**/api/state', async route => {
        reads++;
        if (reads === 1) { await held.promise; await route.fulfill({ json: old, headers: { ETag: '"old"' } }); }
        else await route.fulfill({ status: 503, json: { error: 'Unavailable' } });
      });
      await tell(page, 'ac-push-prepare', f.origin + path);
      await expect.poll(() => reads).toBe(1);
      await pane.getByRole('textbox', { name: 'Message', exact: true }).fill('Confirm during prepare');
      await page.clock.runFor(600); // The input rests half a second before a press sends.
      const sent = page.waitForResponse(response => response.url().endsWith('/api/commands') && response.request().method() === 'POST');
      await pane.getByRole('button', { name: 'Send', exact: true }).click();
      await sent;
      held.resolve();
      await expect.poll(() => reads).toBe(2);
      await page.clock.runFor(12_000);
      await expect(pane.locator('form[aria-label="Message composer"]').getByRole('button', { name: 'Attach an image', exact: true })).toBeDisabled();
    } finally { await f.closeRouted(page); }
  });

  test('a rejected key seen by a speculative prepare blocks sending while identity recovery is held', async ({ page }) => {
    await pauseClock(page);
    const f = new Fixture();
    try {
      await f.start();
      const { path } = await discuss(f, 'Rejected prepare target');
      await f.openAuthenticated(page, path);
      const pane = selected(page);
      await expect(pane).toContainText('Rejected prepare target');
      await register(page);
      const posts: string[] = [];
      page.on('request', request => { if (request.url().endsWith('/api/commands') && request.method() === 'POST') posts.push(request.url()); });
      const identity = Promise.withResolvers<void>();
      let asked = 0;
      await page.route('**/api/identity', async route => { asked++; await identity.promise; await route.fulfill({ status: 404, json: { error: 'No commander identity accompanies this request.' } }); });
      await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }));
      await tell(page, 'ac-push-prepare', f.origin + path);
      await expect.poll(() => asked).toBe(1);
      const form = pane.locator('form[aria-label="Message composer"]');
      await expect(form.getByRole('button', { name: 'Attach an image', exact: true })).toBeDisabled();
      await pane.getByRole('textbox', { name: 'Message', exact: true }).fill('Typed while identity is held');
      await expect(form.getByRole('button', { name: /^Send/ })).toBeDisabled();
      expect(posts, 'a command was posted while the key was rejected').toEqual([]);
      identity.resolve();
      await expect(page.getByLabel(/access key/i).first()).toBeVisible();
      expect(posts).toEqual([]);
    } finally { await f.closeRouted(page); }
  });

  test('a slow older state response cannot replace fresh push content or live Hangul composition', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      const { thread, path } = await discuss(f, 'Push target'), url = f.origin + path;
      await comment(f, thread, 'Old message');
      await f.openAuthenticated(page, path, { 'overlord:vkb:lang': 'ko' });
      const pane = selected(page);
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
      await comment(f, thread, 'New message from push');
      const fresh = await hold(page);
      await tell(page, 'ac-push-open', url);
      await expect(updating(page)).toBeVisible();
      fresh.release();
      await expect(pane).toContainText('New message from push');
      await expect(updating(page)).toHaveCount(0);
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
