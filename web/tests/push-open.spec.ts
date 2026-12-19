import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { shot } from './comment-fixture.ts';

function pushPath(f: Fixture, thread: string) {
  const view = f.show();
  const board = view.boards.list.find(b => b.threads.includes(thread));
  return '/agent-company/' + [...(board?.repository ? [board.repository] : []), board?.key ?? 'other', thread].map(encodeURIComponent).join('/');
}

const phone = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true } as const;

test.describe('push notification open', () => {
  test.use(phone);

  test('a deep link holds a skeleton until the target conversation is on screen', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Push target', session: 'fixture-codex' })).result.thread as string;
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Latest comment from push' });
      const path = pushPath(f, thread);
      await f.connect(page);
      const held = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => { await held.promise; await route.continue(); });
      await page.goto(f.origin + path);
      const skeleton = page.locator('[data-notice="workspace-target-loading"]');
      await expect(skeleton).toBeVisible();
      await expect(page.getByRole('region', { name: /whiteboard/, exact: false })).toHaveCount(0);
      await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toHaveCount(0);
      await info.attach('push-deep-link-skeleton', { body: await shot(page, info, 'push-deep-link-skeleton-390'), contentType: 'image/png' });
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
      await info.attach('push-deep-link-target', { body: await shot(page, info, 'push-deep-link-target-390'), contentType: 'image/png' });
    } finally { await f.close(); }
  });

  test('a push click on the already open conversation replaces stale content with a skeleton', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Push target', session: 'fixture-codex' })).result.thread as string;
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Old message' });
      const path = pushPath(f, thread);
      const url = f.origin + path;
      await f.connect(page);
      await page.goto(url);
      const pane = page.getByRole('complementary', { name: 'Selected conversation' });
      await expect(pane).toContainText('Old message');
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'New message from push' });
      const held = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => { await held.promise; await route.continue(); });
      await page.evaluate(target => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type: 'ac-push-open', url: target } })), url);
      const skeleton = page.locator('[data-notice="workspace-target-loading"]');
      await expect(skeleton).toBeVisible();
      await expect(pane).toHaveCount(0);
      await expect(page.getByText('Old message', { exact: true })).toHaveCount(0);
      await info.attach('push-focus-skeleton', { body: await shot(page, info, 'push-focus-skeleton-390'), contentType: 'image/png' });
      held.resolve();
      await expect(pane).toContainText('New message from push');
      await expect(skeleton).toHaveCount(0);
      await expect(page).toHaveURL(url);
      await info.attach('push-focus-updated', { body: await shot(page, info, 'push-focus-updated-390'), contentType: 'image/png' });
    } finally { await f.close(); }
  });
});
