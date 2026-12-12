import { expect, test, type Locator, type Page } from '@playwright/test';
import { kept, message, open, pane, send, shot, started } from './comment-fixture.ts';

const phone = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const longBoard = ['Alpha plan', ...Array.from({ length: 8 }, (_, i) => 'More work ' + i)];
const scroll = (box: Locator) => box.evaluate(el => Math.round(el.scrollTop));

async function attachImage(page: Page) {
  await pane(page).getByLabel('Attach images', { exact: true }).setInputFiles({
    name: 'attachment.png', mimeType: 'image/png', buffer: await page.screenshot({ clip: { x: 0, y: 0, width: 160, height: 80 } }),
  });
  await expect(pane(page).locator('.thumb img')).toBeVisible();
}

async function docked(page: Page) {
  const row = page.locator('.vkb-bottom');
  await expect(row).toHaveCount(1);
  await expect(row).toBeInViewport({ ratio: 1 });
  expect(await row.evaluate(el => Math.round(innerHeight - el.getBoundingClientRect().bottom))).toBe(8);
}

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
  test('a decision and its redo share one keyboard below the scrolling conversation', async ({ page, browserName }, info) => {
    const f = await started(page);
    try {
      const thread = f.show().comments[0].thread;
      await f.enroll();
      await f.frame(thread);
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Earlier discussion.\n'.repeat(45) });
      await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: 'When should we move the board?', options: ['Move now', 'Wait until tomorrow'], respondent: 'commander', affects: [], supersedes: null });
      await page.reload();
      await open(page, 'First use, without the friction');
      const answer = pane(page).getByLabel('Your answer', { exact: true });
      await expect(answer).toHaveAttribute('placeholder', 'Your opinion (optional)');
      await answer.tap();
      await docked(page);
      expect(await answer.evaluate(el => getComputedStyle(el, '::placeholder').color)).toBe('rgba(0, 0, 0, 0)');
      const keys = pane(page).locator('.vkb-bottom');
      await expect(keys).toBeVisible();
      await shot(page, info, browserName + '-decision');
      await expect(answer).toBeFocused();
      await expect(answer).toBeInViewport({ ratio: 1 });
      await expect(pane(page).getByRole('button', { name: 'Send answer ↗' })).toBeInViewport({ ratio: 1 });
      await expect(pane(page).locator('.pane-body .vkb')).toHaveCount(0);
      await expect(keys).toBeInViewport({ ratio: 1 });
      const reader = pane(page).locator('.pane-body');
      const top = await keys.boundingBox();
      const behind = await scroll(page.locator('.stage'));
      const previous = await scroll(reader);
      await move(page, reader, -1, browserName === 'chromium');
      await expect.poll(() => scroll(reader)).toBeLessThan(previous - 24);
      expect(await keys.boundingBox()).toEqual(top);
      expect(await scroll(page.locator('.stage'))).toBe(behind);
      expect(await page.evaluate(() => scrollY)).toBe(0);
      await expect(pane(page).getByRole('button', { name: 'Move now' })).toBeInViewport({ ratio: 1 });
      await expect(answer).toBeFocused();
      await pane(page).locator('.vkb-letters button').first().tap();
      await expect(answer).toHaveValue('q');
      await pane(page).getByRole('button', { name: 'Hide keyboard', exact: true }).tap();
      await expect(keys).toHaveCount(0);
      await expect(message(page)).toBeVisible();
      await expect(answer).toHaveValue('q');
      await answer.tap();
      await pane(page).getByRole('button', { name: 'Redo this decision instead' }).tap();
      const redo = pane(page).getByLabel('Why should this be redone?', { exact: true });
      await redo.tap();
      await expect(keys).toHaveCount(1);
      await pane(page).locator('.vkb-letters button').first().tap();
      await expect(redo).toHaveValue('q');
      await expect(answer).toHaveValue('q');
      await pane(page).getByRole('button', { name: 'Cancel', exact: true }).tap();
      await expect(keys).toHaveCount(0);
      await expect(message(page)).toBeVisible();

      // A lost receipt must still be recoverable when the ordinary composer is hidden.
      await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
      await message(page).fill('Unconfirmed');
      await send(page).tap();
      const retry = page.getByRole('button', { name: 'Retry saved submission' });
      await expect(retry).toBeEnabled();
      await answer.tap();
      await docked(page);
      await expect(retry).toBeInViewport({ ratio: 1 });
    } finally { await f.close(); }
  });

  test('editing a written message takes over the same bottom row', async ({ page, browserName }, info) => {
    const f = await started(page);
    try {
      await open(page, 'Alpha plan');
      await message(page).tap();
      for (let i = 0; i < 4; i++) {
        await message(page).fill('Draft for review ' + i + '\n' + 'Earlier words.\n'.repeat(4));
        await pane(page).locator('.write').tap();
        await expect(kept(page)).toHaveCount(i + 1);
      }
      await attachImage(page);
      const keys = pane(page).locator('.vkb-bottom');
      await docked(page);
      const position = await keys.boundingBox();
      const first = kept(page).first();
      await first.getByRole('button', { name: 'Edit', exact: true }).tap();
      const edit = first.getByLabel('Edit written message', { exact: true });
      // The reader and edit stay reachable on both sides of the handoff.
      const reachable = async () => {
        for (const box of [pane(page).locator('.pane-body'), edit]) {
          expect(await box.evaluate(el => {
            const r = el.getBoundingClientRect();
            return el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
          })).toBe(true);
        }
      };
      await reachable();
      await edit.tap();
      await shot(page, info, browserName + '-written-edit');
      await expect(edit).toBeFocused();
      await expect(edit).toBeInViewport({ ratio: 1 });
      await expect(kept(page).locator('.vkb')).toHaveCount(0);
      expect(await keys.boundingBox()).toEqual(position);
      await edit.fill('A changed draft');
      await first.getByRole('button', { name: 'Hide keyboard' }).tap();
      await expect(keys).toHaveCount(0);
      await expect(edit).toHaveValue('A changed draft');
      await reachable();
      await first.getByRole('button', { name: 'Cancel', exact: true }).tap();
      await expect(first).toContainText('Draft for review 0');
    } finally { await f.close(); }
  });

  test('a board edit releases the keys when a conversation covers it', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
    const f = await started(page);
    try {
      const board = await f.fresh(page);
      const field = board.getByRole('textbox', { name: 'New post-it' });
      await field.tap();
      await docked(page);
      await field.fill('Board draft');
      await board.locator('.write').tap();
      await board.getByRole('button', { name: 'Edit', exact: true }).tap();
      const edit = board.getByLabel('Edit written message', { exact: true });
      await edit.tap();
      await docked(page);
      await expect(board.locator('.vkb')).toHaveCount(0);
      await expect(edit).toBeFocused();
      await edit.fill('');
      const keys = page.getByRole('group', { name: 'Virtual keyboard' });
      for (const name of ['ㅎ', 'ㅏ']) await keys.getByRole('button', { name, exact: true }).tap();
      await expect(edit).toHaveValue('하');
      await field.tap();
      await docked(page);
      await expect(edit).toHaveValue('하');
      await edit.tap();
      await open(page, 'Alpha plan');
      await expect(page.locator('.vkb')).toHaveCount(0);
      await message(page).tap();
      await docked(page);
      await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
      await expect(page.locator('.vkb')).toHaveCount(0);
      await expect(edit).toHaveValue('하');
    } finally { await f.close(); }
  });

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
      await attachImage(page);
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
      await shot(page, info, browserName + '-board-focused');
      await page.locator('.stage').evaluate(el => el.scrollTop = el.scrollHeight);
      const last = page.getByRole('button', { name: 'Open conversation: More work 7', exact: true });
      expect(await last.evaluate(el => {
        const r = el.getBoundingClientRect();
        return el.contains(document.elementFromPoint(r.left + r.width / 2, r.bottom - 3));
      })).toBe(true);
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
