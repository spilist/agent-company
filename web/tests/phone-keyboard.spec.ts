import { test, expect, type Browser, type Locator, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { standalone, started, open, pane, message, send, kept, shot, longBoard, stood, toAnswer, toMessage } from './comment-fixture.ts';

const png = { name: 'observation.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') };

async function keyboardContext(browser: Browser, scheme: 'light' | 'dark', { manualClock = false } = {}) {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: scheme });
  const page = await context.newPage();
  if (manualClock) {
    await page.clock.install({ time: 0 }); // Pause before navigation, with the target safely in the future.
    await page.clock.pauseAt(Date.now());
  }
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  await open(page, 'Alpha plan');
  await message(page).tap();
  const kbd = page.getByRole('group', { name: 'Virtual keyboard' });
  await expect(kbd).toBeVisible();
  return { context, page, f, kbd };
}

test('a touch composer keeps Korean composition and English insertion at the active caret', async ({ browser }) => {
  const { context, page, f, kbd } = await keyboardContext(browser, 'light');
  const tap = (name: string) => kbd.getByRole('button', { name, exact: true }).tap();
  const input = message(page);
  try {
    await expect(input).toHaveAttribute('inputmode', 'none');
    await kbd.getByRole('button', { name: 'ㅎ', exact: true }).click({ delay: 250 }); // A stalled page holds a quick tap as long.
    await tap('ㅏ');
    await expect(input).toHaveValue('하');
    expect(await input.evaluate(el => (el as HTMLTextAreaElement).selectionStart)).toBe(1);
    await expect(page.getByLabel('Composing', { exact: true })).toHaveCount(0);
    await tap('Backspace');
    await expect(input).toHaveValue('ㅎ');
    for (const key of ['ㅏ', 'ㄴ', 'ㄱ', 'ㅡ', 'ㄹ']) await tap(key);
    await expect(input).toBeFocused();
    await pane(page).getByRole('button', { name: 'Hide keyboard', exact: true }).tap();
    await expect(input).toHaveValue('한글');
    await expect(input).not.toBeFocused();
    await expect(kbd).toHaveCount(0);

    await input.tap();
    await tap('Switch language · hold or swipe up for Emoji / Math');
    await input.fill('AB');
    await input.evaluate(el => {
      const field = el as HTMLTextAreaElement;
      field.setSelectionRange(1, 1);
      field.dispatchEvent(new Event('select', { bubbles: true }));
    });
    // One key from each row exercises different hitboxes without sweeping the alphabet.
    for (const key of ['q', 'a', 'z']) await tap(key);
    // An arrow picked from a letter beside the arrow pad moves the caret and types no letter.
    const g = (await kbd.getByRole('button', { name: 'g', exact: true }).boundingBox())!, x = g.x + g.width / 2, y = g.y + g.height / 2;
    await page.mouse.move(x, y); await page.mouse.down(); await page.waitForTimeout(250);
    await page.mouse.move(x - 40, y, { steps: 4 }); await page.mouse.up();
    expect(await input.evaluate(el => (el as HTMLTextAreaElement).selectionStart)).toBeLessThan(4);
    await pane(page).getByRole('button', { name: 'Hide keyboard', exact: true }).tap();
    await expect(input).toHaveValue('AqazB');

    // A held letter beside the arrow pad types if the finger trembles or returns, not if drawn aside to no arrow.
    await input.tap();
    await input.fill('');
    const g2 = (await kbd.getByRole('button', { name: 'g', exact: true }).boundingBox())!, gx = g2.x + g2.width / 2, gy = g2.y + g2.height / 2;
    const holdMove = async (...moves: [number, number][]) => {
      await page.mouse.move(gx, gy); await page.mouse.down(); await page.waitForTimeout(250);
      for (const [dx, dy] of moves) await page.mouse.move(gx + dx, gy + dy);
      await page.mouse.up();
    };
    await holdMove([5, 5]);
    await expect(input).toHaveValue('g');
    await holdMove([20, 20]);
    await expect(input).toHaveValue('g');
    await holdMove([8, 8], [-30, 0]);
    await expect(input).toHaveValue('g');
    expect(await input.evaluate(el => (el as HTMLTextAreaElement).selectionStart)).toBe(0);
    await holdMove([8, 8], [2, 2]);
    await expect(input).toHaveValue('gg');

    await input.fill('');
    const holdThen = async (charName: string, otherName: string) => {
      const ch = kbd.getByRole('button', { name: charName, exact: true });
      const other = kbd.getByRole('button', { name: otherName, exact: true });
      await ch.dispatchEvent('pointerdown', { pointerId: 11, bubbles: true, cancelable: true, clientX: 1, clientY: 1 });
      await other.dispatchEvent('pointerdown', { pointerId: 12, bubbles: true, cancelable: true, clientX: 1, clientY: 1 });
      await other.dispatchEvent('pointerup', { pointerId: 12, bubbles: true, cancelable: true, clientX: 1, clientY: 1 });
      await ch.dispatchEvent('pointerup', { pointerId: 11, bubbles: true, cancelable: true, clientX: 1, clientY: 1 });
    };
    await holdThen('a', 'Space');
    await expect(input).toHaveValue('a ');
    await holdThen('b', 'Enter');
    await expect(input).toHaveValue('a b\n');
    await holdThen('c', 'Backspace');
    await expect(input).toHaveValue('a b\n');
  } finally { await context.close(); await f.close(); }
});

test('paste works with an image attached', async ({ browser, browserName }) => {
  const { context, page, f, kbd } = await keyboardContext(browser, 'light', { manualClock: true });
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
    await page.clock.runFor(16); // Let the number row finish mounting on its first frame.
    const row = (await kbd.getByRole('group', { name: 'Number and shortcut row' }).boundingBox())!;
    const x = row.x + row.width / 2, y = row.y + row.height / 2;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.clock.runFor(30); // Driver stalls must not turn the swipe into a 200 ms hold.
    // Start below the swipe threshold, cross it, then continue dragging.
    await page.mouse.move(x + 40, y, { steps: 2 });
    await page.mouse.move(x + 160, y);
    await page.mouse.up();
    await page.clock.resume();
    const paste = kbd.getByRole('button', { name: 'Paste clipboard', exact: true });
    await expect(paste).toBeInViewport({ ratio: 1 });
    await paste.tap();
    await expect(message(page)).toHaveValue('CLIP');

    // A clipboard read and a file choice that end after the input turned do not follow it.
    await f.enroll();
    const thread = (await f.state()).comments.find(c => c.body === 'Alpha plan')!.thread;
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Keep it?', options: ['Keep'], respondent: 'commander', affects: [], supersedes: null });
    await expect(pane(page).getByRole('button', { name: /^Answer the decision/ })).toBeVisible();
    await page.evaluate(() => Object.defineProperty(navigator.clipboard, 'readText', { configurable: true, value: () => new Promise(read => Object.assign(window, { read })) }));
    await paste.tap();
    const choosing = page.waitForEvent('filechooser');
    await pane(page).getByRole('button', { name: 'Attach an image', exact: true }).tap();
    const chooser = await choosing;
    await toAnswer(page);
    await chooser.setFiles(png);
    await page.evaluate(() => (window as unknown as { read: (text: string) => void }).read('LATE'));
    await expect(pane(page).getByLabel('Your answer', { exact: true })).toHaveValue('');
    await pane(page).getByRole('button', { name: 'Hide keyboard', exact: true }).tap();
    await expect(pane(page).locator('.thumb img')).toHaveCount(0);
    await toMessage(page);
    await expect(message(page)).toHaveValue('CLIP');
    await expect(pane(page).locator('.thumb img')).toHaveCount(2);
  } finally { await context.close(); await f.close(); }
});

test('a large picture arrives smaller although the phone drops the request, then its answer', async ({ browser }) => {
  const { context, page, f } = await keyboardContext(browser, 'light');
  try {
    const noise = await page.evaluate(() => {
      const canvas = Object.assign(document.createElement('canvas'), { width: 500, height: 2500 }), pen = canvas.getContext('2d')!, picture = pen.createImageData(500, 2500);
      picture.data.forEach((_, i) => { picture.data[i] = i % 4 === 3 ? 255 : 120 + Math.random() * 40; });
      pen.putImageData(picture, 0, 0);
      return canvas.toDataURL('image/png').split(',')[1]!;
    });
    const large = Buffer.from(noise, 'base64'), sent: number[] = [];
    await page.route('**/images', route => {
      sent.push(route.request().postDataBuffer()!.length);
      if (sent.length === 1) return route.abort('connectionreset');
      return sent.length === 2 ? route.fulfill({ contentType: 'application/json', body: '{"id":' }) : route.continue();
    });
    await pane(page).getByLabel('Attach images', { exact: true }).setInputFiles({ name: 'large.png', mimeType: 'image/png', buffer: large });
    await expect(pane(page).locator('.thumb img')).toBeVisible();
    const [row, field] = [(await pane(page).locator('.thumbs').boundingBox())!, (await message(page).boundingBox())!];
    expect(row.y + row.height, 'pictures stand above the words, which keep the whole width').toBeLessThanOrEqual(field.y);
    expect(field.width).toBeGreaterThanOrEqual(row.width - 1);
    expect(sent).toHaveLength(3);
    expect(sent[2]).toBeLessThan(large.length / 2);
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
      await expect(page.locator('.vkb-bottom')).toBeInViewport({ ratio: 1 });
      await shot(page, info, browserName + '-board-focused');
      await page.locator('.stage').evaluate(el => el.scrollTop = el.scrollHeight);
      const last = page.getByRole('button', { name: 'Open conversation: More work 7', exact: true });
      expect(await last.evaluate(el => {
        const r = el.getBoundingClientRect();
        return el.contains(document.elementFromPoint(r.left + r.width / 2, r.bottom - 3));
      })).toBe(true);
      await board.getByRole('button', { name: 'Hide keyboard' }).tap();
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

// Check both edges without Playwright scrolling the target into view for us.
async function reachable(target: Locator) {
  await expect(target).toBeInViewport({ ratio: 1 });
  expect(await target.evaluate(el => {
    const r = el.getBoundingClientRect();
    return [r.top + 2, r.bottom - 2].every(y => el.contains(document.elementFromPoint(r.left + r.width / 2, y)));
  })).toBe(true);
}

async function panel(page: Page, field: Locator) {
  await expect(field).toBeFocused();
  await reachable(field);
  const keys = page.getByRole('group', { name: 'Virtual keyboard' });
  await expect(keys).toHaveCount(1);
  // The number strip snaps to its new width in a ResizeObserver after resize.
  const bounds = () => keys.evaluate(el => {
    const rect = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();
    const dock = rect('.shell > .keyboard');
    const rows = ['.vkb-mid', '.vkb-letters', '.vkb-bottom'].map(rect);
    return {
      edges: [dock.left, dock.right, dock.bottom],
      space: [rect('.frame').bottom, rect('.toolbar').bottom].every(y => y <= dock.top),
      // Overlord leaves three pixels on each side. A wide wrapper with narrow keys fails.
      widths: rows.map(r => [r.left, r.right]),
      bottom: rows[2].bottom,
      hits: rows.every((r, i) => [12, innerWidth - 12].every(x => {
        const y = r.top + r.height / (i === 1 ? 6 : 2);
        const button = document.elementFromPoint(x, y)?.closest('button');
        return button && el.contains(button);
      })),
    };
  });
  await expect.poll(bounds).toEqual({
    edges: [0, 390, 844], space: true, widths: [[3, 387], [3, 387], [3, 387]], bottom: 802, hits: true,
  });
}

test.describe('standalone keyboard', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test('one phone panel for every editor in installed app mode', async ({ page }, info) => {
    const theme = 'dark';
    const f = new Fixture();
    try {
      await standalone(page, f, theme);
      const tokens = page.getByRole('button', { name: 'Capacity', exact: true });
      const close = async (button: Locator) => {
        await button.tap();
        await expect(page.locator('.vkb')).toHaveCount(0);
        await expect.poll(() => page.locator('.frame').evaluate(el => el.getBoundingClientRect().bottom)).toBe(844);
      };
      async function capture(name: string, field: Locator) {
        await field.tap();
        if (name === 'opinion' || name === 'request') {
          await tokens.tap();
          await expect(page.locator('.rail-row .quota').last()).toBeInViewport({ ratio: 1 });
        }
        await panel(page, field);
        await shot(page, info, theme + '-' + name);
      }

      const request = page.getByRole('textbox', { name: 'New request', exact: true });
      await capture('request', request);
      await tokens.tap();
      await close(page.getByRole('button', { name: 'Hide keyboard' }));
      const form = page.getByRole('form', { name: 'New request composer', exact: true });
      await request.fill('Review the page');
      await form.getByLabel('Attach images', { exact: true }).setInputFiles(png);
      await expect(form.locator('.thumb img')).toBeVisible();
      const toolbar = page.getByRole('toolbar', { name: 'Views' });
      const boards = 'Boards and decisions';
      for (const [name, pressed] of [['Links', 'Links'], ['Terminals', 'Terminals'], ['Terminals', boards], ['Links', 'Links'], ['Links', ''], [boards, boards], [boards, '']] as const) {
        await toolbar.getByRole('button', { name, exact: true }).tap();
        expect(await toolbar.locator('button[aria-pressed=true]').evaluateAll(all => all.map(el => el.getAttribute('aria-label')))).toEqual(pressed ? [pressed] : []);
        if (pressed === 'Links') await expect(page.getByRole('heading', { name: 'Links', exact: true })).toBeInViewport({ ratio: 1 });
        if (pressed === boards) {
          const stage = page.locator('.stage'), list = page.locator('.side.menu .list');
          await expect(page.locator('[inert] > .stage')).toHaveCount(1);
          const behind = await stage.evaluate(el => el.scrollTop);
          expect(await list.evaluate(el => { el.scrollTo(0, el.scrollHeight); return el.scrollTop; })).toBeGreaterThan(0);
          await expect(list.getByRole('link').last()).toBeInViewport();
          expect(await stage.evaluate(el => el.scrollTop)).toBe(behind);
        }
      }
      await expect(form.locator('.thumb img')).toBeVisible();
      await expect(request).toHaveValue('Review the page');
      await expect(request).not.toBeFocused();

      await page.locator('.decision .grounds').first().tap();
      const opinion = pane(page).getByLabel('Your answer', { exact: true });
      await capture('opinion', opinion);
      await page.getByRole('button', { name: 'ㅎ', exact: true }).tap();
      await expect(opinion).toHaveValue('ㅎ');
      const actions = pane(page).locator('[data-decision-composer] .row button');
      await expect(actions).toHaveCount(6);
      for (const action of await actions.all()) await reachable(action);
      expect(await actions.evaluateAll(items => new Set(items.map(el => el.getBoundingClientRect().top)).size)).toBe(1);
      expect(await actions.evaluateAll(items => items.filter((el, i) => { const r = el.getBoundingClientRect(); return r.left < (items[i - 1] ?? el.closest('form')!.parentElement!).getBoundingClientRect()[i ? 'right' : 'left'] || el.scrollWidth > el.clientWidth; }).length), 'no control covers another').toBe(0);
      await tokens.tap();
      await close(pane(page).getByRole('button', { name: 'Hide keyboard' }));
      await expect(opinion).toHaveValue('ㅎ');

      await (await stood(pane(page).getByRole('button', { name: 'Later', exact: true }))).tap();
      await expect(message(page)).toBeVisible();
      await capture('conversation', message(page));
      await message(page).fill('Check the board before the next review.');
      await pane(page).locator('.write').tap();
      await kept(page).getByRole('button', { name: 'Edit', exact: true }).tap();
      const edit = kept(page).getByLabel('Edit written message', { exact: true });
      await capture('edit', edit);
      await reachable(kept(page).getByRole('button', { name: 'Save', exact: true }));
      await close(kept(page).getByRole('button', { name: 'Save', exact: true }));

      const board = await f.fresh(page);
      const field = board.getByRole('textbox', { name: 'New post-it' });
      const heights = () => page.locator('.toolbar, .stage').evaluateAll(nodes => nodes.map(node => node.clientHeight));
      const before = await heights();
      await capture('board', field);
      await page.locator('.vkb-letters button').first().tap();
      await expect(field).not.toHaveValue('');
      await close(board.getByRole('button', { name: 'Hide keyboard' }));
      await expect.poll(heights).toEqual(before);
      await expect(field).not.toHaveValue('');
      await field.tap();
      await board.getByRole('button', { name: 'Send', exact: true }).tap();
      await expect(field).toHaveValue('');
      await expect(page.locator('.vkb')).toHaveCount(0);
      await page.locator('.note-content').first().tap();
      await message(page).tap();
      await page.locator('.vkb-letters button').first().tap();
      await expect(message(page)).not.toHaveValue('');
    } finally { await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });

  // Model the two installations independently of the application's fitted rectangle.
  // The OS owns the first 47 pixels only when the app starts below the status bar.
  for (const surface of ['below', 'translucent'] as const) test(`short dynamic viewport with ${surface} status bar`, async ({ page }, info) => {
    const f = new Fixture();
    try {
      await standalone(page, f, 'dark', surface);
      const origin = surface === 'below' ? 47 : 0;
      const end = async (el: Locator) => origin + await el.evaluate(node => node.getBoundingClientRect().bottom);
      const settings = page.getByRole('toolbar').getByRole('button', { name: 'Settings', exact: true });
      const board = page.locator('.board-stack');
      const idle = async () => [await end(page.locator('.shell')), await end(settings), await end(board), await end(board.locator('> .composer'))];
      expect(await idle()).toEqual([844, 810, 810, 810]);
      await reachable(settings);
      await shot(page, info, surface + '-idle');
      await page.getByRole('textbox', { name: 'New request', exact: true }).tap();
      const keys = page.locator('.vkb-bottom');
      await expect(keys).toBeVisible();
      for (const button of [keys.locator('button').first(), keys.locator('.vkb-space'), keys.locator('button').last()]) {
        await reachable(button);
        expect(await end(button)).toBeLessThanOrEqual(802);
      }
      expect(await end(keys)).toBe(802);
      await shot(page, info, surface + '-typing');
      await page.getByRole('button', { name: 'Hide keyboard' }).tap();
      await expect.poll(idle).toEqual([844, 810, 810, 810]);
    } finally { await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });

  test('the shipped stylesheet reports its viewport and applies the browser inset', async ({ page, browserName }, info) => {
    const f = new Fixture();
    try {
      if (browserName === 'chromium') {
        const session = await page.context().newCDPSession(page);
        await session.send('Emulation.setSafeAreaInsetsOverride', { insets: { top: 47, bottom: 34 } });
      }
      await standalone(page, f, 'light', 'native');
      const insets = await page.evaluate(() => {
        const el = document.createElement('div');
        el.style.cssText = 'padding-top:env(safe-area-inset-top);padding-bottom:env(safe-area-inset-bottom)';
        document.body.append(el);
        const style = getComputedStyle(el);
        const result = [parseFloat(style.paddingTop), parseFloat(style.paddingBottom)];
        el.remove();
        return result;
      });
      if (browserName === 'chromium') expect(insets).toEqual([47, 34]);
      const [top, bottom] = insets;
      const settings = page.getByRole('toolbar').getByRole('button', { name: 'Settings', exact: true });
      expect(await page.locator('.board-stack').evaluate(el => el.getBoundingClientRect().bottom)).toBe(844 - bottom);
      expect(await settings.evaluate(el => el.getBoundingClientRect().bottom)).toBeLessThanOrEqual(844 - bottom);
      await page.getByRole('textbox', { name: 'New request', exact: true }).tap();
      const space = page.locator('.vkb-space');
      await reachable(space);
      expect(await space.evaluate(el => el.getBoundingClientRect().bottom)).toBe(836 - bottom);
      await page.getByRole('button', { name: 'Hide keyboard' }).tap();
      await settings.tap();
      await page.getByText('About this page', { exact: true }).tap();
      const reading = page.locator('.company-settings code').filter({ hasText: 'Screen' });
      await expect(reading).toContainText(`vh 844px, dvh 844px, safe top ${top}px, bottom ${bottom}px, shell 844`);
      await shot(page, info, 'viewport');
      console.log(await reading.textContent(), bottom === 0 ? 'Zero native inset cannot validate an iPhone home indicator.' : 'Browser-supplied insets');
    } finally { await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });

  for (const slot of ['the answer', 'Message']) test(`a pending syllable in ${slot} survives moving the keyboard between phone and desktop`, async ({ page }) => {
    const f = new Fixture();
    try {
      await standalone(page, f, 'light');
      await page.locator('.decision .grounds').first().tap();
      if (slot === 'Message') await pane(page).getByRole('button', { name: 'Write a message', exact: true }).tap();
      const field = slot === 'Message' ? message(page) : pane(page).getByLabel('Your answer', { exact: true });
      await field.tap();
      const keys = page.getByRole('group', { name: 'Virtual keyboard' });
      await keys.getByRole('button', { name: 'ㅎ', exact: true }).tap();
      await keys.getByRole('button', { name: 'ㅏ', exact: true }).tap();
      await page.setViewportSize({ width: 1280, height: 844 });
      await expect(pane(page).locator('.vkb')).toBeVisible();
      await expect(field).toHaveValue('하');
      await page.setViewportSize({ width: 390, height: 844 });
      await expect(page.locator('.shell > .keyboard')).toBeVisible();
      await panel(page, field);
      await keys.getByRole('button', { name: 'ㄴ', exact: true }).tap();
      await expect(field).toHaveValue('하ㄴ');
    } finally { await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });

  test('a shorter phone keeps the decision and draft controls in reach with Capacity open', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await standalone(page, f, 'light');
      await page.setViewportSize({ width: 390, height: 664 });
      await page.locator('.decision .grounds').first().tap();
      const answer = pane(page).getByLabel('Your answer', { exact: true });
      await answer.tap();
      const tokens = page.getByRole('button', { name: 'Capacity', exact: true });
      await tokens.tap();
      await reachable(answer);
      await tokens.tap();
      await pane(page).getByRole('button', { name: 'Hide keyboard' }).tap();
      await (await stood(pane(page).getByRole('button', { name: 'Later', exact: true }))).tap();
      await expect(message(page)).toBeVisible();
      const field = message(page);
      await field.fill('Earlier line\n'.repeat(14));
      await pane(page).getByLabel('Attach images', { exact: true }).setInputFiles(png);
      const image = pane(page).locator('.thumb img');
      await expect(image).toBeVisible();
      await field.tap();
      await tokens.tap();
      await shot(page, info, 'short-draft');
      await reachable(field);
      await reachable(send(page));
      await expect(image).toBeInViewport({ ratio: 1 });
      expect(await pane(page).locator('.pane-body').evaluate(el => el.clientHeight)).toBeGreaterThanOrEqual(83);
      await page.setViewportSize({ width: 844, height: 390 });
      await expect(page.locator('.vkb-bottom')).toBeInViewport({ ratio: 1 });
      await expect(page.locator('.capacity')).toBeVisible();
      const cap = await page.locator('#RailPanel').evaluate(el => ({
        height: el.getBoundingClientRect().height,
        max: parseFloat(getComputedStyle(el).maxHeight),
        tap: parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--tap')),
      }));
      expect(cap.max).toBeCloseTo(cap.tap, 0);
      expect(cap.height).toBeLessThanOrEqual(cap.tap + 1);
      await reachable(field);
      await reachable(send(page));
      await shot(page, info, 'landscape-keyboard-tokens');
    } finally { await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });
});

for (const saved of [false, true]) test(`a decision arriving while the touch keyboard is open on ${saved ? 'a saved-message edit' : 'Message'} never interrupts the words`, async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  try {
    const thread = (await f.state()).comments[0].thread;
    await f.enroll();
    await open(page, 'Alpha plan');
    const keys = page.getByRole('group', { name: 'Virtual keyboard' });
    const key = (name: string) => keys.getByRole('button', { name, exact: true });
    if (saved) {
      await message(page).fill('Draft');
      await pane(page).locator('.write').tap();
      await pane(page).getByRole('group', { name: 'Written message', exact: true }).getByRole('button', { name: 'Edit', exact: true }).tap();
    }
    const field = saved ? pane(page).getByLabel('Edit written message', { exact: true }) : message(page);
    const before = saved ? 'Draft' : '';
    await field.tap();
    for (const name of ['ㅎ', 'ㅏ']) await key(name).tap();
    await expect(field).toHaveValue(`${before}하`);
    const place = await field.boundingBox();

    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Ship the change?', options: ['Ship', 'Hold'], respondent: 'commander', affects: [], supersedes: null });
    await expect(pane(page).getByRole('button', { name: 'Hold', exact: true })).toBeAttached();
    const answering = pane(page).getByRole('form', { name: 'Decision answer composer', exact: true });
    await expect(answering).toHaveCount(0);
    expect(await field.boundingBox(), 'nothing moves under the fingers').toEqual(place);
    await key('ㄴ').tap();
    await expect(field, 'the syllable goes on').toHaveValue(`${before}한`);

    await pane(page).getByRole('button', { name: 'Hide keyboard', exact: true }).tap();
    await pane(page).getByRole('button', { name: 'Answer the decision', exact: true }).tap();
    const opinion = answering.getByLabel('Your answer', { exact: true });
    await opinion.tap();
    await key('ㄴ').tap();
    await expect(opinion).toHaveValue('ㄴ');
    if (saved) await expect(field, 'keys for the decision never edit other words').toHaveValue(`${before}한`);
    await (await stood(pane(page).getByRole('button', { name: 'Hold', exact: true }))).tap();
    await expect(message(page)).toBeVisible();
    await expect(field).toHaveValue(`${before}한`);
  } finally { await context.close(); await f.close(); }
});
