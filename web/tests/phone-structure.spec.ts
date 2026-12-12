import { expect, test, type Locator, type Page } from '@playwright/test';
import { kept, message, open, pane, send, shot, started } from './comment-fixture.ts';

const phone = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const longBoard = ['Alpha plan', ...Array.from({ length: 8 }, (_, i) => 'More work ' + i)];
const scroll = (box: Locator) => box.evaluate(el => Math.round(el.scrollTop));

async function move(page: Page, reader: Locator, direction: number, chromium: boolean) {
  const { x, y } = await reader.evaluate(el => {
    const r = el.getBoundingClientRect();
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    for (const dy of [-44, 0, 44]) {
      if (!el.contains(document.elementFromPoint(x, y + dy))) throw new Error('Reader covered');
    }
    return { x, y };
  });
  if (!chromium) {
    // Mobile WebKit exposes neither swipes nor wheel input in Playwright.
    await reader.evaluate((el, dy) => el.scrollBy(0, dy), direction * 88);
    return;
  }
  const cdp = await page.context().newCDPSession(page);
  try {
    const point = (i: number) => [{ x, y: y + direction * (44 - i * 11) }];
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: point(0) });
    for (let i = 1; i <= 8; i++) {
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: point(i) });
      await page.waitForTimeout(30);
    }
    await page.waitForTimeout(120);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  } finally { await cdp.detach(); }
}

test.describe('phone workspace', () => {
  test.use(phone);
  test('only the conversation scrolls while typing, including at both ends', async ({ page, browserName }, info) => {
    const f = await started(page, longBoard);
    try {
      const thread = f.show().comments[0].thread;
      const lines = Array.from({ length: 50 }, (_, i) => 'Message line ' + (i + 1) + ' · Read the earlier discussion.');
      await f.apply('fixture-codex', { operation: 'comment', thread, body: '사령관이 터미널에서 할 일: printf "Check the project status"\n' + lines.join('\n') });
      await page.route('**/api/state', async route => {
        const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
        const state = await response.json();
        await route.fulfill({ response, json: { ...state, overlord: f.origin }, headers: { ...response.headers(), etag: '' } });
      });
      await page.reload();
      await page.evaluate(() => {
        document.documentElement.style.setProperty('--st', '47px');
        document.documentElement.style.setProperty('--sb', '34px');
      });
      await open(page, 'Alpha plan');
      await expect(pane(page).getByRole('button', { name: 'Open terminal' })).toBeVisible();
      await expect(pane(page).locator('.command')).toBeVisible();
      const stage = page.locator('.stage');
      const behind = await scroll(stage);
      const box = pane(page).locator('.pane-body');
      const field = message(page);
      await field.fill('Earlier draft\n'.repeat(15));
      await field.press('Control+Enter');
      await expect(kept(page)).toHaveCount(1);
      await field.fill('Check this message.\nA second line\nA third line');
      await pane(page).getByLabel('Attach images', { exact: true }).setInputFiles({
        name: 'attachment.png', mimeType: 'image/png', buffer: await page.screenshot({ clip: { x: 0, y: 0, width: 160, height: 80 } }),
      });
      await expect(pane(page).locator('.thumb img')).toBeVisible();
      await field.tap();
      await expect(pane(page).locator('.vkb-bottom')).toBeInViewport({ ratio: 1 });
      const line = pane(page).locator('article.message .prose').last();
      const start = await scroll(box);
      const top = (await line.boundingBox())!.y;
      expect(await box.evaluate(el => el.clientHeight)).toBeGreaterThan(100);
      const moveReader = (direction: number) => move(page, box, direction, browserName === 'chromium');
      const stable = async () => {
        await expect(field).toBeFocused();
        expect(await scroll(stage)).toBe(behind);
        await expect(stage).toHaveCSS('overflow-y', 'hidden');
        expect(await page.evaluate(() => {
          window.scrollBy(0, 300);
          const outer = Array.from(document.querySelectorAll('.shell, .frame, .pane, .reader'));
          return [scrollY, document.documentElement.scrollHeight - innerHeight, ...outer.map(el => el.scrollTop)];
        })).toEqual([0, 0, 0, 0, 0, 0]);
      };
      await moveReader(-1);
      await expect.poll(() => scroll(box)).toBeLessThan(start - 24);
      await page.waitForTimeout(550);
      expect((await line.boundingBox())!.y).toBeGreaterThan(top + 24);
      await stable();
      const previous = await scroll(box);
      await moveReader(-1);
      await expect.poll(() => scroll(box)).toBeLessThan(previous - 24);
      await shot(page, info, browserName + '-reading-focused');
      const longDraft = 'Long draft\n'.repeat(12);
      await field.fill(longDraft);
      await pane(page).locator('.vkb-letters button').first().tap();
      await expect(field).toHaveValue(longDraft + 'q');
      await expect.poll(() => field.evaluate(el => el.scrollHeight - el.scrollTop - el.clientHeight)).toBeLessThanOrEqual(1);
      await expect(pane(page).locator('.thumb img')).toBeInViewport({ ratio: 1 });
      expect(await box.evaluate(el => el.clientHeight)).toBeGreaterThan(100);
      await expect(pane(page).locator('.vkb-bottom')).toBeInViewport({ ratio: 1 });
      for (const direction of [-1, 1]) {
        await box.evaluate((el, sign) => el.scrollTo(0, sign * el.scrollHeight), direction);
        await moveReader(direction);
        await stable();
      }
      await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
      await expect(stage).toHaveCSS('overflow-y', 'auto');
      expect(await scroll(stage)).toBe(behind);
    } finally { await f.close(); }
  });

  test('board and conversation taps, focus and held actions never expose mouse hints', async ({ page, browserName }, info) => {
    const f = await started(page, longBoard);
    try {
      const board = await f.fresh(page);
      const field = board.getByRole('textbox', { name: 'New post-it' });
      const empty = board.locator('.send');
      await field.tap();
      await expect(empty).toBeDisabled();
      const r = (await empty.boundingBox())!;
      await page.touchscreen.tap(r.x + 15, r.y + 15);
      const noHints = async () => {
        await expect(page.locator('[role="tooltip"]:visible, .action[title]')).toHaveCount(0);
      };
      await noHints();
      const hoverRules = await page.evaluate(() => {
        function active(rules: CSSRuleList): string[] {
          return Array.from(rules).flatMap(rule => {
            if (rule instanceof CSSMediaRule) return matchMedia(rule.conditionText).matches ? active(rule.cssRules) : [];
            if (!(rule instanceof CSSStyleRule) || !rule.selectorText.includes(':hover')) return [];
            const selector = rule.selectorText.replaceAll(':hover', '');
            return document.querySelector(selector) ? [rule.selectorText] : [];
          });
        }
        return Array.from(document.styleSheets).flatMap(sheet => active(sheet.cssRules));
      });
      expect(hoverRules).toEqual([]);
      await field.tap();
      await expect(field).toBeFocused();
      await page.locator('.stage').evaluate(el => el.scrollBy(0, 180));
      expect(await scroll(page.locator('.stage'))).toBeGreaterThan(100);
      expect(await page.evaluate(() => scrollY)).toBe(0);
      await expect(board.locator('.vkb-bottom')).toBeInViewport({ ratio: 1 });
      await board.locator('.keyboard-toggle').tap();
      await open(page, 'Alpha plan');
      await message(page).tap();
      await message(page).fill('A draft for the team');
      const write = pane(page).locator('.write');
      await write.tap();
      await expect(kept(page)).toHaveCount(1);
      await noHints();
      const button = send(page);
      const submissions = await button.evaluateHandle(el => {
        const events: Event[] = [];
        el.closest('form')!.addEventListener('submit', event => events.push(event));
        return events;
      });
      await button.focus();
      await noHints();
      await button.dispatchEvent('pointerdown', { pointerType: 'touch' });
      await page.waitForTimeout(550);
      await button.dispatchEvent('pointerup', { pointerType: 'touch' });
      await button.dispatchEvent('click', { detail: 1 });
      expect(await submissions.evaluate(events => events.length)).toBe(0);
      await noHints();
      await expect(kept(page)).toHaveCount(1);
      await shot(page, info, browserName + '-touch-send');
      await button.tap();
      expect(await submissions.evaluate(events => events.length)).toBe(1);
      await expect(kept(page)).toHaveCount(0);
      await expect(pane(page).locator('article.message').filter({ hasText: 'A draft for the team' })).toHaveCount(1);
      await noHints();
    } finally { await f.close(); }
  });
});

test('a mouse can still discover the shortcuts', async ({ page }) => {
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    await message(page).fill('A draft');
    await message(page).blur();
    for (const button of [pane(page).locator('.write'), send(page)]) {
      await button.hover();
      await expect(button.getByRole('tooltip')).toBeVisible();
      await expect(button.getByRole('tooltip')).toContainText('Enter');
    }
  } finally { await f.close(); }
});
