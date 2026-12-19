import { test, expect, type Page } from '@playwright/test';
import { Fixture, pauseClock } from './workspace-fixture.ts';
import { open, pane, shot } from './comment-fixture.ts';

const phone = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true } as const;

async function discuss(f: Fixture, bodies: string[]) {
  for (const body of bodies) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' });
}

async function clipboard(page: Page, kind: 'empty' | 'denied') {
  await page.evaluate((kind) => {
    const readText = kind === 'empty' ? async () => '' : async () => { throw new Error('Clipboard denied'); };
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { readText, writeText: async () => {} } });
  }, kind);
}

const languageKey = 'Switch language · hold or swipe up for Emoji / Math';

test.describe('phone notice lifetimes', () => {
  test.use(phone);

  test('the clipboard notice expires, restarts on another failure, and clears on the next virtual-key input', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      await discuss(f, ['Alpha plan', 'Beta plan']);
      await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
      await pauseClock(page);
      await f.connect(page);
      await clipboard(page, 'empty');
      const field = page.getByRole('textbox', { name: 'New request', exact: true });
      await field.tap();
      const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
      await expect(keyboard).toBeVisible();
      await keyboard.getByRole('button', { name: languageKey, exact: true }).tap();
      await page.clock.runFor(16);
      const notice = page.locator('[data-notice="composer-clipboard"]');
      await expect(notice).toHaveCount(0);
      const paste = async () => {
        await keyboard.getByRole('button', { name: 'Control', exact: true }).tap();
        await keyboard.getByRole('button', { name: 'v', exact: true }).tap();
      };
      await paste();
      await expect(notice).toBeVisible();
      await expect(notice).toContainText('The clipboard was empty, so nothing was pasted.');
      await expect(notice).toHaveAttribute('role', 'alert');
      await expect(notice).toBeInViewport();
      await shot(page, info, 'composer-clipboard-shown-390');
      await page.clock.fastForward(6999);
      await expect(notice).toBeVisible();
      await page.clock.fastForward(2);
      await expect(notice).toHaveCount(0);
      await shot(page, info, 'composer-clipboard-cleared-390');
      // A second failure restarts the full seven seconds.
      await paste();
      await expect(notice).toBeVisible();
      await page.clock.fastForward(5000);
      await paste();
      await page.clock.fastForward(5000);
      await expect(notice).toBeVisible();
      await page.clock.fastForward(2001);
      await expect(notice).toHaveCount(0);
      // The next virtual-key input dismisses it immediately.
      await paste();
      await expect(notice).toBeVisible();
      await keyboard.getByRole('button', { name: 'q', exact: true }).tap();
      await expect(notice).toHaveCount(0);
      await expect(field).toHaveValue('q');
      // Refused clipboard access names the other problem and clears on input too.
      await clipboard(page, 'denied');
      await paste();
      await expect(notice).toContainText('Clipboard access was not available.');
      await shot(page, info, 'composer-clipboard-denied-390');
      await keyboard.getByRole('button', { name: 'w', exact: true }).tap();
      await expect(notice).toHaveCount(0);
    } finally { await f.close(); }
  });

  test('the answer clipboard notice obeys the same lifetime and next-input clearance', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Alpha plan', session: 'fixture-codex' })).result.thread as string;
      await f.enroll();
      await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: 'Which path?', options: [], respondent: 'commander', affects: [], supersedes: null });
      await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
      await pauseClock(page);
      await f.connect(page);
      await f.zoom(page);
      await open(page, 'Alpha plan');
      const field = pane(page).getByLabel('Your answer', { exact: true });
      await field.tap();
      const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
      await expect(keyboard).toBeVisible();
      await keyboard.getByRole('button', { name: languageKey, exact: true }).tap();
      await page.clock.runFor(16);
      await clipboard(page, 'empty');
      const notice = pane(page).locator('[data-notice="answer-clipboard"]');
      const paste = async () => {
        await keyboard.getByRole('button', { name: 'Control', exact: true }).tap();
        await keyboard.getByRole('button', { name: 'v', exact: true }).tap();
      };
      await paste();
      await expect(notice).toBeVisible();
      await expect(notice).toContainText('The clipboard was empty, so nothing was pasted.');
      await expect(notice).toBeInViewport();
      await shot(page, info, 'answer-clipboard-shown-390');
      await page.clock.fastForward(7001);
      await expect(notice).toHaveCount(0);
      await paste();
      await expect(notice).toBeVisible();
      await keyboard.getByRole('button', { name: 'q', exact: true }).tap();
      await expect(notice).toHaveCount(0);
      await expect(field).toHaveValue('q');
    } finally { await f.close(); }
  });

  test('one cancelled observation stays quiet and the reconnect banner leaves after a successful read', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      await discuss(f, ['Alpha plan', 'Beta plan']);
      await pauseClock(page);
      await f.connect(page);
      const banner = page.locator('[data-notice="workspace-disconnected"]');
      await expect(banner).toHaveCount(0);
      await page.evaluate(() => {
        const seen: boolean[] = [];
        (window as unknown as { __disconnectSeen: boolean[] }).__disconnectSeen = seen;
        const record = () => seen.push(!!document.querySelector('[data-notice="workspace-disconnected"]'));
        new MutationObserver(record).observe(document.body, { childList: true, subtree: true });
        record();
      });
      const seen = () => page.evaluate(() => (window as unknown as { __disconnectSeen: boolean[] }).__disconnectSeen.some(Boolean));
      // Safari cancels a request when another page opens; one miss waits for the next observation.
      await page.route('**/api/state', route => route.abort('failed'), { times: 1 });
      await page.clock.fastForward(3000);
      await page.waitForTimeout(120);
      expect(await seen()).toBe(false);
      await page.clock.fastForward(3000);
      await page.waitForTimeout(120);
      await expect(banner).toHaveCount(0);
      expect(await seen()).toBe(false);
      // Two consecutive misses surface the banner, and a successful read clears it.
      await page.route('**/api/state', route => route.abort('failed'), { times: 2 });
      await page.clock.fastForward(3000);
      await page.waitForTimeout(120);
      await expect(banner).toHaveCount(0);
      await page.clock.fastForward(3000);
      await expect(banner).toBeVisible();
      await expect(banner).toContainText('Disconnected · showing last observation.');
      const reconnect = banner.getByRole('button', { name: 'Reconnect', exact: true });
      await expect(reconnect).toBeInViewport();
      await shot(page, info, 'reconnect-banner-shown-390');
      await reconnect.tap();
      await expect(banner).toHaveCount(0);
      await shot(page, info, 'reconnect-banner-cleared-390');
      await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    } finally { await f.close(); }
  });

  test('uncertain submission and login need stay past a minute and clear when the cause resolves', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      await discuss(f, ['Alpha plan', 'Beta plan']);
      await pauseClock(page);
      await f.connect(page);
      await page.route('**/api/commands', route => route.abort('failed'));
      await page.getByRole('textbox', { name: 'New request', exact: true }).fill('Keep this request');
      await page.getByRole('button', { name: 'Send', exact: true }).tap();
      const pending = page.locator('[data-notice="workspace-pending"]');
      await expect(pending).toBeVisible();
      await expect(pending).toContainText('A message has no confirmed receipt. Your original input is saved.');
      const retry = pending.getByRole('button', { name: 'Retry saved submission', exact: true });
      await expect(retry).toBeInViewport();
      await shot(page, info, 'pending-submission-390');
      await page.clock.fastForward(60000);
      await expect(pending).toBeVisible();
      await expect(retry).toBeInViewport();
      await shot(page, info, 'pending-submission-after-60s-390');
      await page.unroute('**/api/commands');
      await retry.tap();
      await expect(pending).toHaveCount(0);
      await expect.poll(() => f.show().comments.some(c => c.body === 'Keep this request')).toBe(true);
      // A rejected access key returns to login; it stays until the key connects again.
      await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }));
      await page.clock.fastForward(3000);
      const welcome = page.getByRole('heading', { name: 'Connect to the workspace', exact: true });
      await expect(welcome).toBeVisible();
      await shot(page, info, 'login-required-390');
      await page.clock.fastForward(60000);
      await expect(welcome).toBeVisible();
      await shot(page, info, 'login-required-after-60s-390');
      await page.unroute('**/api/state');
      await page.getByLabel('Access key', { exact: true }).fill(f.token);
      await page.getByRole('button', { name: 'Connect', exact: true }).tap();
      await expect(welcome).toHaveCount(0);
      await expect(page.getByRole('textbox', { name: 'New request', exact: true })).toBeVisible();
    } finally { await f.close(); }
  });
});
