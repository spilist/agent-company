import { expect, test } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { Fixture } from './workspace-fixture.ts';

test('device settings preserve the selected route on errors and verify Overlord enrollment replies', async ({ page }) => {
  const fixture = new Fixture();
  const writes: Record<string, unknown>[] = [];
  let stored = { route: 'off', decisions: true, comments: true };
  let refuse = false;
  let vapid = 'AQID';
  try {
    await fixture.start();
    await page.addInitScript(() => {
      Object.defineProperty(window, 'Notification', { value: { requestPermission: async () => 'granted' } });
      Object.defineProperty(window, 'PushManager', { value: function PushManager() {} });
      const previous = { endpoint: 'https://push.test/ac', options: { applicationServerKey: new Uint8Array([1, 2, 3]).buffer }, getKey: () => new Uint8Array([1, 2, 3]).buffer, unsubscribe: async () => { Object.assign(window, { oldUnsubscribed: true }); return true; } };
      Object.defineProperty(navigator, 'serviceWorker', { value: { register: async () => ({ pushManager: { getSubscription: async () => previous, subscribe: async () => previous } }) } });
      const original = window.open;
      window.open = (url, target, features) => {
        const popup = original.call(window, 'about:blank', target, features);
        Object.assign(window, { testPopup: popup, testPopupUrl: String(url) });
        return popup;
      };
    });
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
    await expect(page.getByText(/On iPhone or iPad, add this page to your Home Screen/)).toBeVisible();
    await expect(page.getByText('Push notifications', { exact: true })).toHaveCount(0);
    await expect(page.getByText(/5 notifications are retrying; 4 may have been delivered/)).toBeVisible();
    await expect(page.getByText(/3 notifications were rejected, 2 were dropped/)).toBeVisible();
    const delivery = page.getByRole('combobox', { name: 'Notification delivery' });
    await expect(delivery).toHaveValue('off');
    await delivery.selectOption('ac');
    await expect(delivery).toHaveValue('ac');
    expect(writes.at(-1)).toMatchObject({ route: 'ac', subscription: { endpoint: 'https://push.test/ac' } });
    await page.getByLabel('New agent comments on unfinished post-its').click();
    await expect(page.getByLabel('New agent comments on unfinished post-its')).not.toBeChecked();
    expect(writes.at(-1)).toMatchObject({ route: 'ac', comments: false });
    refuse = true;
    await delivery.selectOption('off');
    await expect(page.getByRole('region', { name: 'Notifications' }).getByRole('alert')).toContainText('Save failed');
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
    await expect(page.getByRole('region', { name: 'Notifications' }).getByRole('alert')).toContainText('Forget failed');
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

  } finally { await fixture.close(); }
});

test('worker opens only workspace URLs and falls back for foreign destinations', async ({ page }) => {
  const code = await readFile('static/sw.js', 'utf8');
  await page.goto('about:blank');
  const opened = await page.evaluate(async code => {
    const handlers: Record<string, (event: any) => void> = {};
    const destinations: string[] = [];
    const fake = {
      location: { origin: 'https://ac.test' },
      clients: { matchAll: async () => [], openWindow: async (url: string) => { destinations.push(url); } },
      addEventListener: (type: string, callback: (event: any) => void) => { handlers[type] = callback; },
    };
    new Function('self', code)(fake);
    for (const url of ['/agent-company/ac/mission:test/thread', 'https://evil.test/agent-company/', '/other']) {
      let waiting: Promise<unknown> | undefined;
      handlers.notificationclick({ notification: { data: { url }, close() {} }, waitUntil(promise: Promise<unknown>) { waiting = promise; } });
      await waiting;
    }
    return destinations;
  }, code);
  expect(opened).toEqual(['https://ac.test/agent-company/ac/mission:test/thread', 'https://ac.test/agent-company/', 'https://ac.test/agent-company/']);
});
