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
      await page.evaluate(() => {
        (window as unknown as { shifts: number }).shifts = 0;
        (window as unknown as { shiftLog: string[] }).shiftLog = [];
        new PerformanceObserver(list => { for (const entry of list.getEntries() as unknown as { value: number; hadRecentInput: boolean }[]) if (!entry.hadRecentInput) { (window as unknown as { shifts: number }).shifts += entry.value; (window as unknown as { shiftLog: string[] }).shiftLog.push(JSON.stringify({ value: entry.value, sources: (entry as unknown as { sources: { node?: Element; previousRect: DOMRect; currentRect: DOMRect }[] }).sources.map(s => [s.node?.outerHTML.slice(0, 140), s.previousRect.y, s.currentRect.y]) })); } }).observe({ type: 'layout-shift' });
      });
      await send(page).click();
      await held;
      await page.waitForTimeout(800);
      await shot(page, info, `${name}-sending`);
      release();
      await expect(conversation.getByText('A message to send', { exact: true })).toBeVisible();
      await page.waitForTimeout(1000);
      const shifts = await page.evaluate(() => ({ value: (window as unknown as { shifts: number }).shifts, log: (window as unknown as { shiftLog: string[] }).shiftLog }));
      expect(shifts.value, shifts.log.join('\n')).toBe(0);
    } finally { release(); await f.close(); }
  });
}
