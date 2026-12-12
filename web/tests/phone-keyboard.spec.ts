import { test, expect, type Browser, type Locator, type Page } from '@playwright/test';
import { started, open, pane, message, send, kept, shot, longBoard } from './comment-fixture.ts';

const png = { name: 'observation.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') };

async function keyboardContext(browser: Browser, scheme: 'light' | 'dark') {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: scheme });
  const page = await context.newPage();
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  await open(page, 'Alpha plan');
  await message(page).tap();
  const kbd = pane(page).getByRole('group', { name: 'Virtual keyboard' });
  await expect(kbd).toBeVisible();
  return { context, page, f, kbd };
}

/** The fast-typing target: real touch taps with a minimum gap between them. */
async function typeKeys(page: Page, kbd: Locator, names: string[], gapMs: number, expected: string) {
  for (const name of names) {
    const start = Date.now();
    await kbd.getByRole('button', { name, exact: true }).tap();
    await page.waitForTimeout(Math.max(0, gapMs - (Date.now() - start)));
  }
  await pane(page).getByRole('button', { name: 'Toggle virtual keyboard', exact: true }).tap();
  const state = await page.evaluate(() => {
    const ta = document.querySelector('textarea[aria-label="Message"]') as HTMLTextAreaElement;
    return { value: ta.value, ghosts: document.querySelectorAll('.composer [aria-label="Composing"]').length };
  });
  expect(state.ghosts, 'no composition is rendered away from the input').toBe(0);
  expect(state.value, `typing at ${gapMs}ms gaps`).toBe(expected);
}

test('virtual keyboard follows the page colour mode and the red dot is round', async ({ browser }) => {
  for (const scheme of ['light', 'dark'] as const) {
    const { context, page, f } = await keyboardContext(browser, scheme);
    try {
      const metrics = await page.evaluate(() => {
        const face = document.querySelector('.vkb-letters .vkb-cube-front') as HTMLElement;
        const nub = document.querySelector('.vkb-nub') as HTMLElement;
        const r = nub.getBoundingClientRect();
        const match = /oklch\(([\d.]+)/.exec(getComputedStyle(face).backgroundImage);
        return { lightness: match ? Number(match[1]) : 0, aspect: r.width > 0 ? r.width / r.height : 0 };
      });
      expect(metrics.aspect, 'the red dot is a circle').toBeGreaterThan(0.95);
      expect(metrics.aspect, 'the red dot is a circle').toBeLessThan(1.05);
      if (scheme === 'light') expect(metrics.lightness, 'a light page has a light keyboard').toBeGreaterThan(0.85);
      else expect(metrics.lightness, 'a dark page keeps a dark keyboard').toBeLessThan(0.4);
    } finally { await context.close(); await f.close(); }
  }
});

test('composition shows only at the cursor and clears stepwise', async ({ browser }) => {
  const { context, page, f, kbd } = await keyboardContext(browser, 'light');
  try {
    await kbd.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    await kbd.getByRole('button', { name: 'ㅏ', exact: true }).tap();
    const state = await page.evaluate(() => {
      const ta = document.querySelector('textarea[aria-label="Message"]') as HTMLTextAreaElement;
      return { value: ta.value, sel: ta.selectionStart, ghosts: document.querySelectorAll('.composer [aria-label="Composing"]').length };
    });
    expect(state.ghosts, 'no composition is rendered away from the input').toBe(0);
    expect(state.value, 'the composing syllable sits in the input').toBe('하');
    expect(state.sel, 'the caret is after the composing syllable').toBe(1);
    await kbd.getByRole('button', { name: 'Backspace', exact: true }).tap();
    await expect(message(page)).toHaveValue('ㅎ');
    await kbd.getByRole('button', { name: 'Backspace', exact: true }).tap();
    await expect(message(page)).toHaveValue('');
  } finally { await context.close(); await f.close(); }
});

test('fast Korean and English typing loses nothing at 50, 80 and 120 ms', async ({ browser }) => {
  test.setTimeout(300000);
  for (const gap of [50, 80, 120]) {
    const { context, page, f, kbd } = await keyboardContext(browser, 'light');
    try {
      await typeKeys(page, kbd, ['ㅎ', 'ㅏ', 'ㄴ', 'ㄱ', 'ㅡ', 'ㄹ'], gap, '한글');
    } finally { await context.close(); await f.close(); }
  }
  for (const gap of [50, 80, 120]) {
    const { context, page, f, kbd } = await keyboardContext(browser, 'light');
    try {
      // switch to English, type a word at the same gaps
      await kbd.getByRole('button', { name: 'Switch language · hold or swipe up for Emoji / Math', exact: true }).tap();
      await typeKeys(page, kbd, ['k', 'e', 'y', 'b', 'o', 'a', 'r', 'd'], gap, 'keyboard');
    } finally { await context.close(); await f.close(); }
  }
});

test('insertion lands at the caret', async ({ browser }) => {
  const { context, page, f, kbd } = await keyboardContext(browser, 'light');
  try {
    await kbd.getByRole('button', { name: 'Switch language · hold or swipe up for Emoji / Math', exact: true }).tap();
    await message(page).fill('AB');
    await page.evaluate(() => {
      const ta = document.querySelector('textarea[aria-label="Message"]') as HTMLTextAreaElement;
      ta.focus();
      ta.setSelectionRange(1, 1);
      ta.dispatchEvent(new Event('select', { bubbles: true }));
    });
    await kbd.getByRole('button', { name: 'z', exact: true }).tap();
    await pane(page).getByRole('button', { name: 'Toggle virtual keyboard', exact: true }).tap();
    await expect(message(page)).toHaveValue('AzB');
  } finally { await context.close(); await f.close(); }
});

test('paste works with an image attached', async ({ browser, browserName }) => {
  const { context, page, f, kbd } = await keyboardContext(browser, 'light');
  try {
    await pane(page).getByLabel('Attach images', { exact: true }).setInputFiles(png);
    await expect(pane(page).locator('.thumb img')).toBeVisible();
    if (browserName === 'webkit') {
      // WebKit rejects clipboard-write permission. Supply the read result without touching the Mac clipboard.
      await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: { readText: async () => 'CLIP' } }));
    } else {
      await context.grantPermissions(['clipboard-read', 'clipboard-write']);
      await page.evaluate(() => navigator.clipboard.writeText('CLIP'));
    }
    // the paste key lives on the shortcuts page of the number row; swipe it into view
    const mid = page.locator('.vkb-mid');
    const mb = (await mid.boundingBox())!;
    await page.mouse.move(mb.x + mb.width / 2, mb.y + mb.height / 2);
    await page.mouse.down();
    await page.mouse.move(mb.x + mb.width / 2 + 160, mb.y + mb.height / 2, { steps: 8 });
    await page.mouse.up();
    await page.waitForTimeout(300);
    await kbd.getByRole('button', { name: 'Paste clipboard', exact: true }).tap();
    await expect(message(page)).toHaveValue('CLIP');
  } finally { await context.close(); await f.close(); }
});

test('writing keeps the phone keyboard down and closing blurs the input', async ({ browser }) => {
  const { context, page, f, kbd } = await keyboardContext(browser, 'light');
  try {
    expect(await page.evaluate(() => (document.querySelector('textarea[aria-label="Message"]') as HTMLTextAreaElement).inputMode)).toBe('none');
    // the search box never takes focus while typing on the virtual keyboard
    await kbd.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    expect(await page.evaluate(() => document.activeElement?.getAttribute('aria-label') ?? '')).not.toBe('Find a conversation');
    await pane(page).getByRole('button', { name: 'Toggle virtual keyboard', exact: true }).tap();
    await expect(page.getByRole('group', { name: 'Virtual keyboard' })).toHaveCount(0);
    expect(await page.evaluate(() => document.activeElement?.getAttribute('aria-label') ?? '')).not.toBe('Message');
  } finally { await context.close(); await f.close(); }
});

test('every letter key at its center inserts its letter', async ({ browser }) => {
  test.setTimeout(180000);
  const { context, page, f, kbd } = await keyboardContext(browser, 'light');
  try {
    await kbd.getByRole('button', { name: 'Switch language · hold or swipe up for Emoji / Math', exact: true }).tap();
    await typeKeys(page, kbd, ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p', 'a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'z', 'x', 'c', 'v', 'b', 'n', 'm'], 0, 'qwertyuiopasdfghjklzxcvbnm');
  } finally { await context.close(); await f.close(); }
});

test('the board keyboard and the phone menu dock at the visible bottom', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  const f = await started(page);
  try {
    const form = await f.fresh(page);
    await form.getByRole('textbox', { name: 'New post-it', exact: true }).tap();
    await expect(form.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible();
    const board = await page.evaluate(() => {
      const form = document.querySelector('[data-board] form.composer') as HTMLElement;
      const r = form.getBoundingClientRect();
      return { bottom: r.bottom, top: r.top, height: r.height };
    });
    expect(board.bottom, 'the board composer ends at the visible bottom').toBeLessThanOrEqual(844);
    expect(board.top, 'the board composer does not cover the board head').toBeGreaterThan(0);
    const key = form.locator('.vkb-letters button').first();
    const touch = await key.evaluate(el => el.dispatchEvent(new Event('touchstart', { bubbles: true, cancelable: true })));
    expect(touch).toBe(false);
    const note = form.getByRole('textbox', { name: 'New post-it', exact: true });
    await note.fill('Editable text');
    await note.selectText();
    expect(await note.evaluate(el => (el as HTMLTextAreaElement).selectionEnd)).toBe(13);
    await form.getByRole('button', { name: 'Send', exact: true }).tap();
    await expect(form.getByRole('group', { name: 'Virtual keyboard' })).toHaveCount(0);
    await message(page).tap();
    await pane(page).locator('.vkb-letters .vkb-key').first().tap();
    await expect(message(page)).not.toHaveValue('');
  } finally { await context.close(); await f.close(); }
});

test.describe('phone workspace', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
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
      expect(await page.locator('.stage').evaluate(el => el.scrollTop)).toBeGreaterThan(100);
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
