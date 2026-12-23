import { test, expect } from '@playwright/test';
import { message, open, pane, send, shot, started } from './comment-fixture.ts';

for (const [name, width, height] of [['phone', 390, 844], ['desktop', 1280, 800]] as const) {
  test(`${name}: sending and message options`, async ({ page }, info) => {
    test.setTimeout(60000);
    await page.setViewportSize({ width, height });
    const f = await started(page, ['First message', 'Another message']);
    let release = () => {};
    const gate = new Promise<void>(resolve => { release = resolve; });
    let requestStarted = () => {};
    const held = new Promise<void>(resolve => { requestStarted = resolve; });
    try {
      await open(page, 'First message');
      const conversation = pane(page).getByRole('region', { name: 'Conversation' });
      const first = conversation.getByRole('article').first();
      await expect(conversation.getByText('Source & receipt')).toBeHidden();
      await first.getByLabel('Message options').click();
      await expect(first.getByText('Source & receipt')).toBeVisible();
      await expect(first.getByText('Original human message')).toBeVisible();
      await shot(page, info, `${name}-message-options`);
      await first.getByLabel('Message options').click();
      await expect(conversation.getByText('Source & receipt')).toBeHidden();
      await message(page).fill('A message to send');
      await page.route('**/api/commands', async route => { requestStarted(); await gate; await route.continue(); }, { times: 1 });
      const geometry = async () => Promise.all([pane(page).boundingBox(), message(page).boundingBox(), send(page).boundingBox()]);
      const before = await geometry();
      const stable = async () => {
        const after = await geometry();
        for (let i = 0; i < before.length; i++) {
          expect(before[i]).not.toBeNull(); expect(after[i]).not.toBeNull();
          for (const key of ['x', 'y', 'width', 'height'] as const) expect(Math.abs(after[i]![key] - before[i]![key]), `${i} ${key}`).toBeLessThan(0.5);
        }
      };
      await send(page).click();
      await held;
      await page.waitForTimeout(800);
      await stable();
      await shot(page, info, `${name}-sending`);
      release();
      await expect(conversation.getByText('A message to send', { exact: true })).toBeVisible();
      await page.waitForTimeout(1000);
      await stable();
    } finally { release(); await f.close(); }
  });
}
