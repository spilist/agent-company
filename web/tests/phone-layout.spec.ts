import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { test, expect, type Page, type Locator } from '@playwright/test';
import { started, open, pane, message, kept, longBoard, readingPosition, afterLayout } from './comment-fixture.ts';
import { Fixture, OVERLORD, listed, nextPoll, pauseClock, serveEmbed, type Answer } from './workspace-fixture.ts';

/** iOS Safari zooms into any focused field under 16px, which offsets every later tap (the typos). */
for (const [width, isMobile] of [[390, true], [700, false]] as const) test(`no field makes a touch screen of ${width}px zoom`, async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width, height: 844 }, hasTouch: true, isMobile }), page = await context.newPage();
  const f = await started(page);
  const small = () => page.evaluate(() => Array.from(document.querySelectorAll('input, textarea, select, [contenteditable]')).filter(el => parseFloat(getComputedStyle(el).fontSize) < 16).map(el => el.outerHTML.slice(0, 160)));
  try {
    await expect(message(page).or(page.getByRole('textbox', { name: 'New post-it', exact: true })).first()).toBeVisible();
    expect(await small()).toEqual([]);
    const menu = page.getByRole('button', { name: 'Boards and decisions', exact: true });
    await menu.tap();
    await expect(page.getByRole('textbox', { name: 'Find a conversation' })).toBeVisible();
    expect(await small()).toEqual([]);
    await menu.tap();
    await open(page, 'Alpha plan');
    await expect(message(page)).toBeVisible();
    expect(await small()).toEqual([]);
    await page.getByRole('button', { name: 'Settings', exact: true }).tap();
    await expect(page.getByRole('combobox', { name: 'Notification delivery', exact: true })).toBeVisible();
    await expect(page.getByPlaceholder('auto (e.g. host-a, host-b)')).toBeVisible();
    expect(await small()).toEqual([]);
    // A field drawn only sometimes: give each kind of field every style that any screen or any part of Overlord scopes to a class, except the forced one of a plain link.
    const styles = readdirSync('dist/workspace', { recursive: true, encoding: 'utf8' }).filter(name => name.endsWith('.css')).map(name => readFileSync(join('dist/workspace', name), 'utf8'));
    for (const content of styles) await page.addStyleTag({ content });
    const pairs = [...new Set(styles.join().match(/\.[\w-]+\.svelte-\w+/g))];
    expect(pairs.length).toBeGreaterThan(300);
    expect(await page.evaluate(pairs => {
      const wrong: string[] = [];
      for (const pair of pairs) for (const tag of ['input', 'textarea', 'select']) for (const own of [true, false]) {
        const outer = document.createElement('div'), field = document.createElement(tag), names = pair.slice(1).split('.');
        outer.className = own ? '' : names.join(' ');
        field.className = own ? names.join(' ') : names[1]!;
        outer.append(field);
        document.body.append(outer);
        if (names[0] !== 'plain' && parseFloat(getComputedStyle(field).fontSize) < 16) wrong.push(`${tag} ${own ? 'as' : 'in'} ${pair}`);
        outer.remove();
      }
      return wrong;
    }, pairs)).toEqual([]);
  } finally { await context.close(); await f.close(); }
});

/** Writing across the 3s refresh and an arriving reply must keep the text, keep focus out of search, and show no stray syllable. */
test('writing keeps its text while the board refreshes', async ({ browser }) => {
  test.setTimeout(60000);
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    await message(page).tap();
    const kbd = page.getByRole('group', { name: 'Virtual keyboard' });
    await expect(kbd).toBeVisible();
    await kbd.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    await kbd.getByRole('button', { name: 'ㅏ', exact: true }).tap();
    await kbd.getByRole('button', { name: 'ㄴ', exact: true }).tap();
    await f.apply('fixture-codex', { operation: 'comment', thread: (await f.state()).comments[0].thread, body: 'Main arrives while you type.' });
    await nextPoll(page);
    await expect(pane(page).getByText('Main arrives while you type.')).toBeVisible();
    await expect(message(page)).toHaveValue('한');
    const state = await page.evaluate(() => {
      const search = document.querySelector('input[aria-label="Find a conversation"]');
      const ghosts = document.querySelectorAll('.composer [aria-label="Composing"], .composer [aria-label="Answer composing"]').length;
      return { focusedSearch: document.activeElement === search, searchValue: search ? (search as HTMLInputElement).value : null, ghosts };
    });
    expect(state.focusedSearch, 'search never takes focus while writing').toBe(false);
    expect(state.searchValue).toBeNull();
    expect(state.ghosts, 'no composition is rendered away from the input').toBe(0);
    await kbd.getByRole('button', { name: 'ㄱ', exact: true }).tap();
    await kbd.getByRole('button', { name: 'ㅡ', exact: true }).tap();
    await kbd.getByRole('button', { name: 'ㄹ', exact: true }).tap();
    await expect(message(page)).toHaveValue('한글');
    await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
    await page.getByRole('button', { name: 'Boards and decisions' }).tap();
    await expect(page.getByLabel('Find a conversation')).toHaveValue('');
  } finally { await context.close(); await f.close(); }
});

/** Installed PWA (stand-alone): the board scrolls by finger and keeps its place when a writing field is focused. */
test('installed PWA lets the board scroll and keeps its place on focus', async ({ browser, browserName }) => {
  test.setTimeout(120000);
  for (const [w, h] of [[390, 844], [844, 390]] as const) {
    const context = await browser.newContext({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true, colorScheme: 'light' });
    await context.addInitScript(() => {
      const view = Object.assign(new EventTarget(), { height: innerHeight, offsetTop: 0, scale: 1 });
      Object.defineProperty(window, 'visualViewport', { value: view });
      const native = window.matchMedia.bind(window);
      window.matchMedia = (query: string) => query === '(display-mode: standalone)' ? { matches: true, media: query, addEventListener: () => {}, removeEventListener: () => {}, onchange: null, addListener: () => {}, removeListener: () => {}, dispatchEvent: () => false } : native(query);
    });
    const page = await context.newPage();
    const f = new Fixture();
    await f.start();
    for (const body of ['Alpha plan', 'Beta plan', 'Gamma plan', 'Delta plan', 'Epsilon plan', 'Zeta plan', 'Eta plan', 'Theta plan']) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' });
    await f.connect(page);
    const stage = page.locator('.stage');
    const y = () => stage.evaluate(el => Math.round(el.scrollTop));
    try {
      // The conversations outside every product start folded; open them as a reader would.
      await page.locator('[data-kind="other"] summary > span').tap();
      const room = await stage.evaluate(el => el.scrollHeight - el.clientHeight);
      expect(room, 'level 0 has scroll room on a phone').toBeGreaterThan(400);
      await stage.evaluate(el => el.scrollTo(0, 400));
      await page.evaluate(() => { const view = window.visualViewport as unknown as EventTarget; view.dispatchEvent(new Event('scroll')); view.dispatchEvent(new Event('resize')); });
      await page.waitForTimeout(500);
      const afterScript = await y();
      expect(afterScript, 'scripted scroll sticks in the installed PWA').toBeGreaterThanOrEqual(300);
      await stage.evaluate(el => el.scrollTo(0, 0));
      await page.waitForTimeout(300);
      await test.step('finger swipe via Chrome DevTools Protocol', async step => {
        step.skip(browserName !== 'chromium', 'CDP requires Chromium');
        const cdp = await context.newCDPSession(page);
        await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: w / 2, y: h / 2 + 80 }] });
        for (let i = 1; i <= 5; i++) {
          await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: w / 2, y: h / 2 + 80 - i * 80 }] });
          await page.waitForTimeout(60);
        }
        await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
        await page.waitForTimeout(900);
        const afterSwipe = await y();
        expect(afterSwipe, 'a finger swipe scrolls in the installed PWA').toBeGreaterThan(100);
        await stage.evaluate(el => el.scrollTo(0, 0));
      });
      await f.zoom(page);
      await stage.evaluate(el => el.scrollTo(0, 400));
      await stage.getByRole('button', { name: 'Open conversation: Alpha plan', exact: true }).evaluate(el => (el as HTMLElement).click());
      const baseline = await y();
      expect(baseline, 'the board is scrolled before the field is focused').toBeGreaterThan(100);
      expect(await page.evaluate(() => window.scrollY)).toBe(0);
      await message(page).focus();
      await page.evaluate(() => { const view = window.visualViewport as unknown as EventTarget; view.dispatchEvent(new Event('scroll')); view.dispatchEvent(new Event('resize')); });
      await page.waitForTimeout(700);
      const afterFocus = await y();
      expect(Math.abs(afterFocus - baseline), 'focusing the message keeps the board place').toBeLessThanOrEqual(10);
      // A keyboard-height occlusion with the message focused must dock the field above it.
      const occluded = Math.max(120, Math.round(h * 0.35));
      await page.evaluate((height) => {
        const view = window.visualViewport as unknown as { height: number; offsetTop: number };
        view.height = height; view.offsetTop = 0;
        (window.visualViewport as unknown as EventTarget).dispatchEvent(new Event('resize'));
      }, h - occluded);
      await page.waitForTimeout(300);
      await expect(page.locator('body')).toHaveClass(/\bkb\b/);
      expect(await message(page).evaluate(el => el.getBoundingClientRect().bottom)).toBeLessThanOrEqual(h - occluded + 1);
      await page.waitForTimeout(600);
      const afterOccluded = await y();
      expect(Math.abs(afterOccluded - baseline), 'the keyboard occlusion keeps the board place too').toBeLessThanOrEqual(10);
    } finally { await context.close(); await f.close(); }
  }
});

const phone = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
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
  test('a decision answer shares one keyboard below the scrolling conversation, which brings the choices above the input once', async ({ page, browserName }) => {
    const f = await started(page);
    try {
      const thread = (await f.state()).comments[0].thread;
      await f.enroll();
      await f.frame(thread);
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Earlier discussion.\n'.repeat(45) });
      await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'When should we move the board?', options: ['Move now', 'Wait until tomorrow'], respondent: 'commander', affects: [], supersedes: null });
      await page.reload();
      await open(page, 'First use, without the friction');
      const answer = pane(page).getByLabel('Your answer', { exact: true });
      await pane(page).getByRole('button', { name: 'Answer the decision', exact: true }).tap();
      await expect(answer).toHaveAttribute('placeholder', 'Your opinion (optional)');
      const controls = page.getByRole('button', { name: /keyboard/i });
      await expect(controls).toHaveCount(0);
      await answer.tap();
      await docked(page);
      // The one bottom input keeps its hint on focus, like the request and message inputs.
      expect(await answer.evaluate(el => getComputedStyle(el, '::placeholder').color)).not.toBe('rgba(0, 0, 0, 0)');
      const keys = page.locator('.vkb-bottom');
      await expect(keys).toBeVisible();
      await expect(answer).toBeFocused();
      await expect(answer).toBeInViewport({ ratio: 1 });
      await expect(pane(page).getByRole('button', { name: 'Send answer ↗' })).toBeInViewport({ ratio: 1 });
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
      await page.locator('.vkb-letters button').first().tap();
      await expect(answer).toHaveValue('q');
      await pane(page).getByRole('button', { name: 'Hide keyboard', exact: true }).tap();
      await expect(keys).toHaveCount(0);
      await expect(controls).toHaveCount(0);
      // The open decision takes the one bottom slot; the conversation's own input waits, hidden.
      await expect(message(page)).toBeHidden();
      await expect(answer).toHaveValue('q');

      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Later discussion.\n'.repeat(45) });
      await expect(pane(page).getByText('Later discussion.').first()).toBeAttached();
      const choices = ['Move now', 'Wait until tomorrow'].map(name => pane(page).getByRole('button', { name }));
      // The commander is reading with the choices at the reader's bottom edge, later messages below.
      await choices[0].evaluate(el => {
        const box = el.closest('.pane-body')!;
        box.scrollTop += Math.ceil(el.getBoundingClientRect().bottom - box.getBoundingClientRect().bottom);
      });
      for (const choice of choices) await expect(choice).toBeInViewport({ ratio: 1 });
      await answer.tap();
      await docked(page);
      for (const choice of choices) await expect(choice).toBeInViewport({ ratio: 1 });
      // Scrolling stays the commander's: toward later messages and past the decision, nothing snaps back.
      const opened = await scroll(reader);
      for (let i = 0; i < 7; i++) await move(page, reader, 1, browserName === 'chromium');
      await expect.poll(() => scroll(reader)).toBeGreaterThan(opened + 400);
      await expect(choices[0]).not.toBeInViewport();
      await expect(answer).toBeFocused();
      await pane(page).getByRole('button', { name: 'Hide keyboard', exact: true }).tap();

      // A lost receipt must still be recoverable when the ordinary composer is hidden.
      await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
      await answer.fill('Unconfirmed');
      await pane(page).getByRole('button', { name: 'Comment', exact: true }).tap();
      const retry = page.getByRole('button', { name: 'Retry saved submission' });
      await expect(retry).toBeEnabled();
      await answer.tap();
      await docked(page);
      await expect(retry).toBeInViewport({ ratio: 1 });
    } finally { await f.close(); }
  });

  test('editing a written message takes over the same bottom row', async ({ page }) => {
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
      const keys = page.locator('.vkb-bottom');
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
      await expect(edit).toBeFocused();
      await expect(edit).toBeInViewport({ ratio: 1 });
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
      await field.fill('A👩‍💻');
      await field.evaluate((node: HTMLTextAreaElement) => { node.setSelectionRange(node.value.length, node.value.length); node.dispatchEvent(new Event('select')); });
      await page.getByRole('group', { name: 'Virtual keyboard' }).getByRole('button', { name: 'Backspace', exact: true }).tap();
      await expect(field).toHaveValue('A');
      await field.fill('Board draft');
      await board.locator('.write').tap();
      await board.getByRole('button', { name: 'Edit', exact: true }).tap();
      const edit = board.getByLabel('Edit written message', { exact: true });
      await edit.tap();
      await docked(page);
      await expect(edit).toBeFocused();
      await edit.fill('');
      const keys = page.getByRole('group', { name: 'Virtual keyboard' });
      for (const name of ['ㅎ', 'ㅏ']) await keys.getByRole('button', { name, exact: true }).tap();
      await expect(edit).toHaveValue('하');
      await field.tap(); await docked(page); await expect(edit).toHaveValue('하');
      await edit.tap(); await keys.getByRole('button', { name: 'ㅎ', exact: true }).tap(); await board.getByRole('button', { name: 'Dictate', exact: true }).tap();
      await expect(page.locator('.vkb')).toHaveCount(0); await expect(field).toBeFocused(); await page.keyboard.type('Spoken');
      await expect(field).toHaveValue('Spoken'); await expect(edit).toHaveValue('하ㅎ');
      await edit.tap(); await docked(page); await open(page, 'Alpha plan');
      await expect(page.locator('.vkb')).toHaveCount(0);
      await message(page).tap();
      await docked(page);
      await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
      await expect(page.locator('.vkb')).toHaveCount(0);
      await expect(edit).toHaveValue('하ㅎ');
    } finally { await f.close(); }
  });

  test('only the conversation scrolls while typing, including at both ends', async ({ page, browserName }) => {
    const f = await started(page, longBoard);
    try {
      const thread = (await f.state()).comments[0].thread;
      const lines = Array.from({ length: 50 }, (_, i) => 'Message line ' + (i + 1) + ' · Read the earlier discussion.');
      await f.apply('fixture-codex', { operation: 'comment', thread, body: '사령관이 터미널에서 할 일: printf "Check the project status"\n' + lines.join('\n') });
      await page.route('**/api/state', async route => {
        const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '', 'ac-base': '' } });
        const state = await response.json();
        await route.fulfill({ response, json: { ...state, overlord: f.origin }, headers: { ...response.headers(), etag: '' } });
      });
      await page.reload();
      await page.evaluate(() => {
        document.documentElement.style.setProperty('--st', '47px');
        document.documentElement.style.setProperty('--sb', '34px');
      });
      await open(page, 'Alpha plan');
      await expect(pane(page).getByRole('button', { name: 'Open terminal' })).toHaveCount(0);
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
      await expect(page.locator('.vkb-bottom')).toBeInViewport({ ratio: 1 });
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
      const longDraft = 'Long draft\n'.repeat(12);
      await field.fill(longDraft);
      await page.locator('.vkb-letters button').first().tap();
      await expect(field).toHaveValue(longDraft + 'q');
      await expect.poll(() => field.evaluate(el => el.scrollHeight - el.scrollTop - el.clientHeight)).toBeLessThanOrEqual(1);
      await expect(pane(page).locator('.thumb img')).toBeInViewport({ ratio: 1 });
      expect(await box.evaluate(el => el.clientHeight)).toBeGreaterThan(100);
      await expect(page.locator('.vkb-bottom')).toBeInViewport({ ratio: 1 });
      for (const direction of [-1, 1]) {
        await box.evaluate((el, sign) => el.scrollTo(0, sign * el.scrollHeight), direction);
        await moveReader(direction);
        await stable();
      }
      await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
      await expect(stage).toHaveCSS('overflow-y', 'auto');
      expect(await scroll(stage)).toBe(behind);
    } finally { await f.closeRouted(page); }
  });
});

test.describe('terminal inside the page', () => {
  test.use({ hasTouch: true });

  /** A conversation long enough to scroll, an Overlord with the same pane number on two hosts, and its fake embedded screen. */
  async function setup(page: Page, width: number, answer?: (host: string, pane: string) => Answer, text?: Promise<void>, twice = false) {
    const f = new Fixture();
    f.overlord = { base: 'http://127.0.0.1:9', page: OVERLORD };
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Check the login on both machines', session: 'fixture-codex' })).result.thread as string;
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Earlier.\n'.repeat(160) });
    if (twice) await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Later.\n'.repeat(160) });
    await page.setViewportSize({ width, height: 844 });
    await page.route('**/api/state*', async route => {
      if (route.request().headers()['ac-thread']) await text;
      const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '', 'ac-base': '' } });
      await route.fulfill({ response, json: { ...await response.json(), overlord: OVERLORD }, headers: { ...response.headers(), etag: '' } });
    });
    await page.route('**/api/sidebar', route => route.fulfill({ json: { hosts: [{ name: 'north', sessions: [listed('%1', 'work:0.0', 'claude')] }, { name: 'south', sessions: [listed('%1', 'south-work:1.0', 'codex')] }] } }));
    const asked = await serveEmbed(page, f.origin, answer);
    await f.connect(page);
    await f.zoom(page, 'Everything else', thread);
    return { f, thread, asked };
  }

  async function choose(page: Page, width: number, host: string) {
    if (width < 900) await page.getByRole('button', { name: 'Boards and decisions' }).click();
    const list = page.getByLabel('Overlord terminals');
    if (!await list.isVisible()) await page.getByRole('button', { name: 'Terminals', exact: true }).click();
    const row = list.locator(`[data-tree-id="${host}|%1"]`);
    if (width < 900) await row.tap(); else await row.click();
  }

  const panel = (page: Page) => page.getByRole('region', { name: 'Terminal', exact: true });
  const frame = (page: Page) => page.frameLocator('.terminal-panel iframe');
  const scroller = (page: Page) => pane(page).locator('.pane-body');

  for (const width of [390, 1280]) test(`a line being read stays when shortened messages above it and its own become whole at ${width}px`, async ({ page }) => {
    let arrive = () => {};
    const { f } = await setup(page, width, undefined, new Promise<void>(done => { arrive = done; }), true);
    try {
      const rest = pane(page).getByText('Loading the rest of this conversation…');
      await expect(rest).toBeVisible();
      const last = pane(page).locator('[data-entry]').last();
      await expect(last).toHaveAttribute('data-preview', 'true');
      const place = async () => { await afterLayout(page); return last.evaluate(el => ({ scroll: el.closest('.pane-body')!.scrollTop, top: el.getBoundingClientRect().top - el.closest('.pane-body')!.getBoundingClientRect().top })); };
      const { top } = await place();
      await scroller(page).evaluate((el, by) => { el.scrollTop += by; }, top + 200);
      const before = await place();
      expect(Math.abs(before.top + 200)).toBeLessThan(1);
      arrive();
      await expect(rest).toHaveCount(0);
      await expect(last).not.toHaveAttribute('data-preview', 'true');
      const after = await place();
      expect(after.scroll - before.scroll).toBeGreaterThan(1000);
      expect(Math.abs(after.top - before.top)).toBeLessThan(1);
    } finally { await f.closeRouted(page); }
  });

  for (const width of [390, 1280]) test(`Terminals opens the chosen host's pane inside AC, takes a key there and returns to the conversation at ${width}px`, async ({ page }) => {
    let arrive = () => {};
    const { f, thread, asked } = await setup(page, width, undefined, new Promise<void>(done => { arrive = done; }));
    try {
      const address = page.url();
      expect(address).toContain(thread);
      await message(page).fill('A draft that must survive');
      // Opening shows a preview first. A line read above its end stays in place when the whole text arrives.
      const rest = pane(page).getByText('Loading the rest of this conversation…');
      await expect(rest).toBeVisible();
      await scroller(page).evaluate(el => { el.scrollTop = 400; });
      const original = await readingPosition(page, scroller(page));
      expect(original.scroll).toBe(400);
      arrive();
      await expect(rest).toHaveCount(0);
      // A delivery line above may take another row meanwhile. The scroll follows it in whole pixels.
      const after = await readingPosition(page, scroller(page));
      expect(after.id).toBe(original.id);
      expect(Math.abs(after.top - original.top)).toBeLessThan(1);
      const depth = await page.evaluate(() => history.length);

      await choose(page, width, 'south');
      await expect(page).toHaveURL(address);
      await expect(page.locator('.terminal-panel iframe')).toHaveAttribute('src', `${OVERLORD}/embed/t/south/1`);
      // The bar names what Overlord itself says the frame shows, so south's %1 cannot pass for north's.
      await expect(panel(page).getByRole('heading')).toHaveText(/south\s+south-work:1\.0 · codex\s*%1/);
      await expect(panel(page).getByRole('button', { name: 'Close', exact: true })).toBeInViewport({ ratio: 1 });
      const box = (await page.locator('.terminal-panel iframe').boundingBox())!;
      expect(box.width).toBeGreaterThanOrEqual(width < 900 ? width - 1 : 600);
      const keys = frame(page).getByLabel('Keys');
      if (width < 900) await keys.tap(); else await keys.click();
      // A release can arrive between keystrokes. The frame owns the input until the user leaves it.
      const manifest = '**/_app/version.json';
      let reloads = 0;
      page.on('request', request => { if (request.isNavigationRequest() && request.frame() === page.mainFrame()) reloads++; });
      await page.route(manifest, route => reloads ? route.continue() : route.fulfill({ json: { version: 'a'.repeat(40) } }));
      const changed = page.waitForResponse(r => r.url().endsWith('/_app/version.json') && r.status() === 200);
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await (await changed).finished();
      await page.keyboard.type('k');
      await expect(frame(page).locator('#out')).toHaveText('south %1 got k');
      expect(reloads).toBe(0);
      const loaded = page.waitForEvent('load');

      if (width >= 900) {
        // Picking another pane while one is open swaps it in place, so one step back still returns.
        await choose(page, width, 'north');
        await expect(panel(page).getByRole('heading')).toHaveText(/north\s+work:0\.0 · claude\s*%1/);
        await expect(page.locator('.terminal-panel iframe')).toHaveCount(1);
        await panel(page).getByRole('button', { name: 'Close', exact: true }).click();
      } else {
        // Overlord's own back inside the frame returns as one browser back does.
        await frame(page).getByRole('button', { name: 'Back to the board' }).tap();
      }
      await expect(page.getByLabel('Overlord terminals')).toBeVisible();
      if (width < 900) await page.getByRole('button', { name: 'Terminals', exact: true }).click();
      await loaded;
      expect(reloads).toBe(1);
      await expect(message(page)).toHaveValue('A draft that must survive');
      await expect(panel(page)).toHaveCount(0);
      await expect(page).toHaveURL(address);
      expect(await page.evaluate(() => history.length)).toBe(depth + (width < 900 ? 2 : 1));
      // The header can resize on reload. Keep the message at the same screen coordinate.
      const restored = await readingPosition(page, scroller(page));
      expect(restored.id).toBe(original.id);
      expect(Math.abs(restored.top - original.top)).toBeLessThanOrEqual(1);
      // Only Overlord's embedded screens were asked for, each without AC's credential.
      expect(asked.map(a => a.path).filter(p => p.startsWith('/embed/'))).toEqual(width < 900 ? ['/embed/t/south/1'] : ['/embed/t/south/1', '/embed/t/north/1']);
      expect(asked.every(a => a.authorization === undefined)).toBe(true);
      if (width >= 900) {
        // Going to a board while a pane is open closes it, and one back then returns to the conversation, not to an empty step.
        await choose(page, width, 'south');
        await page.getByRole('button', { name: 'Terminals', exact: true }).click();
        await page.getByRole('navigation', { name: 'Whiteboards' }).getByRole('link', { name: 'Everything else' }).click();
        await expect(panel(page)).toHaveCount(0);
        await expect(page).not.toHaveURL(address);
        expect(await page.evaluate(() => history.length)).toBe(depth + 1);
        await page.goBack();
        await expect(page).toHaveURL(address);
        await expect(panel(page)).toHaveCount(0);
      }
    } finally { arrive(); await f.closeRouted(page); }
  });

  test('a terminal that does not open, starts late or is gone says so, a swipe inside names the next pane, and back returns to the list', async ({ page }) => {
    await pauseClock(page);
    const { f } = await setup(page, 390, (host) => host === 'south' ? 'missing' : 'silent');
    try {
      const address = page.url();
      await message(page).fill('Still here');
      await choose(page, 390, 'north');
      const alert = panel(page).getByRole('alert');
      await page.clock.fastForward(7999);
      await expect(alert).toHaveCount(0);
      await page.clock.fastForward(1);
      await expect(alert).toContainText('is not answering, is older than AC, or is not configured with this board');
      await expect(alert.getByRole('link', { name: 'Open in Overlord' })).toHaveAttribute('href', `${OVERLORD}/t/north/1?from=${encodeURIComponent(address)}`);
      await alert.getByRole('button', { name: 'Retry', exact: true }).tap();
      await expect(page.locator('.terminal-panel iframe')).toHaveCount(1);
      await expect(alert).toHaveCount(0);
      const embedded = () => page.frames().find(frame => frame.url().startsWith(`${OVERLORD}/embed/t/north/1`))!;
      const say = (message: Record<string, string>) => embedded().evaluate(([m, board]) => parent.postMessage({ overlord: 'terminal', ...m }, board), [message, f.origin] as const);
      await page.clock.fastForward(8000);
      await expect(alert).toContainText('did not open here');
      await say({ state: 'booted' });
      await expect(alert).toHaveCount(0);
      await expect(panel(page).getByRole('status')).toContainText('Opening north %1');
      await say({ state: 'ready', host: 'elsewhere', pane: '%1', target: 'other:2.0', agent: 'codex' });
      await expect(panel(page).getByRole('heading')).toHaveText(/elsewhere\s+other:2\.0 · codex\s*%1/);
      await expect(page.locator('.terminal-panel iframe')).toHaveAttribute('title', 'Terminal elsewhere other:2.0 · codex');
      await expect(page.locator('.terminal-panel iframe')).toHaveAttribute('src', `${OVERLORD}/embed/t/north/1`);
      const heading = panel(page).getByRole('heading');
      await say({ state: 'opening', host: 'far', pane: '%3' });
      await expect(heading).toHaveText(/far\s+%3/);
      await expect(panel(page).getByRole('status')).toContainText('Opening far %3');
      await say({ state: 'unreachable', host: 'gone', pane: '%4', reason: 'no answer' });
      await expect(heading).toHaveText(/gone\s+%4/);
      await expect(alert).toContainText('gone is not answering: no answer');
      await say({ state: 'missing', host: 'closed', pane: '%5' });
      await expect(alert).toContainText('This window is not open on closed now');
      // A message from anywhere but the frame changes nothing.
      await page.evaluate(() => window.postMessage({ overlord: 'terminal', state: 'back' }, '*'));
      await expect(panel(page)).toBeVisible();
      await page.goBack();
      await expect(panel(page)).toHaveCount(0);
      await expect(page).toHaveURL(address);
      await expect(page.getByLabel('Overlord terminals')).toBeVisible();
      await page.goBack();
      await expect(page.getByLabel('Overlord terminals')).toBeHidden();
      await expect(page).toHaveURL(address);
      await expect(message(page)).toHaveValue('Still here');

      await choose(page, 390, 'south');
      await expect(panel(page).getByRole('alert')).toContainText('This window is not open on south now');
      await expect(page.locator('.terminal-panel iframe')).toHaveAttribute('inert', '');
      await panel(page).getByRole('button', { name: 'Close', exact: true }).tap();
      await expect(panel(page)).toHaveCount(0);
      await expect(page).toHaveURL(address);

      await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
      await page.getByRole('navigation', { name: 'Whiteboards' }).getByRole('link', { name: 'Everything else' }).tap();
      await expect(page).not.toHaveURL(address);
      const elsewhere = page.url();
      await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
      await page.goBack();
      await expect(page).toHaveURL(address);
      await expect(page).not.toHaveURL(elsewhere);
      await expect(message(page)).toBeVisible();
    } finally { await f.closeRouted(page); }
  });
});

async function clipboard(page: Page, kind: 'empty' | 'denied') {
  await page.evaluate((kind) => {
    const readText = kind === 'empty' ? async () => '' : async () => { throw new Error('Clipboard denied'); };
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { readText, writeText: async () => {} } });
  }, kind);
}

const languageKey = 'Switch language · hold or swipe up for Emoji / Math';

test.describe('phone notice lifetimes', () => {
  test.use(phone);

  test('the clipboard notice expires, restarts on another failure, and clears on the next virtual-key input, also on an answer', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Alpha plan', session: 'fixture-codex' })).result.thread as string;
      await f.enroll();
      await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which path?', options: [], respondent: 'commander', affects: [], supersedes: null });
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
      await page.clock.fastForward(6999);
      await expect(notice).toBeVisible();
      await page.clock.fastForward(2);
      await expect(notice).toHaveCount(0);
      await paste();
      await expect(notice).toBeVisible();
      await page.clock.fastForward(5000);
      await paste();
      await page.clock.fastForward(5000);
      await expect(notice).toBeVisible();
      await page.clock.fastForward(2001);
      await expect(notice).toHaveCount(0);
      await paste();
      await expect(notice).toBeVisible();
      await keyboard.getByRole('button', { name: 'q', exact: true }).tap();
      await expect(notice).toHaveCount(0);
      await expect(field).toHaveValue('q');
      await clipboard(page, 'denied');
      await paste();
      await expect(notice).toContainText('Clipboard access was not available.');
      await keyboard.getByRole('button', { name: 'w', exact: true }).tap();
      await expect(notice).toHaveCount(0);

      await f.zoom(page);
      await open(page, 'Alpha plan');
      await page.clock.runFor(600); // The input rests half a second before a press turns it.
      await pane(page).getByRole('button', { name: 'Answer the decision', exact: true }).tap();
      const answer = pane(page).getByLabel('Your answer', { exact: true });
      await answer.tap();
      await expect(keyboard).toBeVisible();
      await paste();
      await expect(pane(page).locator('[data-notice="composer-clipboard"]')).toBeInViewport();
      await keyboard.getByRole('button', { name: 'q', exact: true }).tap();
      await expect(notice).toHaveCount(0);
      await expect(answer).toHaveValue('q');
    } finally { await f.close(); }
  });

  test('a short outage or a sleeping phone says nothing and loses no Send, and a long outage offers Reconnect', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await pauseClock(page);
      await f.openAuthenticated(page);
      const field = page.getByRole('textbox', { name: 'New request', exact: true }), send = page.getByRole('button', { name: 'Send', exact: true });
      const banner = page.locator('[data-notice="workspace-disconnected"]');
      await expect(field).toBeVisible();
      await page.evaluate(() => new MutationObserver(() => { if (/reconnect|disconnected/i.test(document.body.innerText)) document.body.dataset.said = 'yes'; }).observe(document.body, { childList: true, subtree: true, characterData: true }));
      const quiet = () => expect(page.locator('body')).not.toHaveAttribute('data-said', 'yes');
      const read = async (cause: () => Promise<void>) => {
        const isRead = (request: { url(): string }) => request.url().endsWith('/api/state');
        const ended = Promise.race([page.waitForEvent('requestfinished', isRead), page.waitForEvent('requestfailed', isRead)]);
        await cause();
        await ended;
        await page.waitForTimeout(120);
      };
      const poll = () => read(() => page.clock.runFor(3000));
      const down = () => page.route('**/api/**', route => route.fulfill({ status: 502, body: 'Bad Gateway' }));
      await down();
      await poll();
      await field.fill('Written while the board restarts');
      await send.tap();
      await expect(page.locator('form').filter({ has: field })).toContainText('it is still in its input');
      await expect(field).toHaveValue('Written while the board restarts');
      await poll();
      await page.unroute('**/api/**');
      await poll();
      await quiet();
      await send.tap();
      await expect(field).toHaveValue('');
      await expect.poll(async () => (await f.state()).comments.map(comment => comment.body)).toEqual(['Written while the board restarts']);

      const hide = (hidden: boolean) => page.evaluate(value => { Object.defineProperty(document, 'hidden', { configurable: true, value }); document.dispatchEvent(new Event('visibilitychange')); }, hidden);
      await page.route('**/api/state', route => route.abort('failed'));
      await poll();
      await hide(true);
      await page.clock.runFor(60_000);
      await read(() => hide(false));
      await poll();
      await page.unroute('**/api/state');
      await poll();
      await quiet();

      await down();
      for (let n = 0; n < 4; n++) await poll();
      await expect(banner).toContainText('Disconnected · showing last observation.');
      await expect(banner.getByRole('button', { name: 'Reconnect', exact: true })).toBeInViewport();
      await page.route('**/api/**', route => route.fulfill({ status: 503, json: { building: true } }));
      await poll();
      await poll();
      await expect(banner).toBeVisible();
      await page.unroute('**/api/**');
      await banner.getByRole('button', { name: 'Reconnect', exact: true }).tap();
      await expect(banner).toHaveCount(0);
      await expect(field).toBeVisible();
    } finally { await f.close(); }
  });

  test('uncertain submission and login need stay past a minute and clear when the cause resolves', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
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
      await page.clock.fastForward(60000);
      await expect(pending).toBeVisible();
      await expect(retry).toBeInViewport();
      await page.unroute('**/api/commands');
      await retry.tap();
      await expect(pending).toHaveCount(0);
      await expect.poll(async () => (await f.state()).comments.some(c => c.body === 'Keep this request')).toBe(true);
      await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }));
      const welcome = page.getByRole('heading', { name: 'Connect to the workspace', exact: true });
      await expect(async () => {
        await nextPoll(page);
        await expect(welcome).toBeVisible({ timeout: 500 });
      }).toPass({ timeout: 10000 });
      await page.clock.fastForward(60000);
      await expect(welcome).toBeVisible();
      await page.unroute('**/api/state');
      await page.getByLabel('Access key', { exact: true }).fill(f.token);
      await page.getByRole('button', { name: 'Connect', exact: true }).tap();
      await expect(welcome).toHaveCount(0);
      await expect(page.getByRole('textbox', { name: 'New request', exact: true })).toBeVisible();
    } finally { await f.close(); }
  });
});

test.describe('phone layout fit', () => {
  test.use(phone);
const rect = (box: Locator) => box.evaluate(el => { const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height, bottom: r.bottom }; });

async function goalWithOneSameTitleTask(f: Fixture, title: string, workTitle: string, repository = 'ac') {
  const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Make the phone home fit.', session: 'fixture-codex' })).result.thread as string;
  await f.enroll();
  await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Second checkout' });
  const source = (await f.state()).comments[0].source;
  const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title, intent: 'Own phone layout failures.', source, reason: 'Interpret the request.' })).result.object as string;
  const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, repository, title: workTitle, requirements: '1. It fits.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
  await f.apply('commander', { operation: 'place_goal', mission, area: 'board', previous: null, reason: 'Board layout.', mission_revision: 1, display_title: title });
  await f.apply('fixture-codex', { operation: 'hold', thread: task, seconds: 60, reason: 'Wait for the gate' });
  return { thread, mission, task };
}

async function openHome(page: import('@playwright/test').Page, f: Fixture) {
  await f.openAuthenticated(page, '/agent-company/');
  await f.whole(page);
}

test('phone rail keeps Capacity and Home together; wider and desktop layouts keep their boundary', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    await goalWithOneSameTitleTask(f, 'Phone layout fits', 'Phone layout fits');
    const check = async (width: number, height: number, touch: boolean, homeBottom: boolean) => {
      const context = await browser.newContext({ viewport: { width, height }, hasTouch: touch, isMobile: width < 500 && touch });
      const page = await context.newPage();
      try {
        await openHome(page, f);
        const bar = page.getByRole('toolbar', { name: 'Views', exact: true });
        const capacity = bar.getByRole('button', { name: 'Capacity', exact: true });
        const home = bar.getByRole('button', { name: 'Home', exact: true });
        await expect(capacity).toBeVisible();
        await expect(home).toBeVisible();
        const cap = await rect(capacity), hom = await rect(home);
        if (homeBottom) expect(hom.y - (cap.y + cap.height), `${width}px desktop keeps Home at the bottom`).toBeGreaterThan(100);
        else expect(hom.y - (cap.y + cap.height), `${width}px narrow rail puts Capacity and Home together`).toBeLessThanOrEqual(4);
        expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
      } finally { await context.close(); }
    };
    await check(390, 844, true, false);
    await check(700, 844, true, false);
    await check(700, 844, false, false);
    await check(1280, 800, false, true);
  } finally { await f.close(); }
});

test('phone composer gives the input a full row, keeps four touch controls, and keeps Write and Send distinct', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    const { task } = await goalWithOneSameTitleTask(f, 'Phone layout fits', 'Phone layout fits');
    await openHome(page, f);
    const form = page.getByRole('form', { name: 'New request composer', exact: true });
    const input = form.getByRole('textbox', { name: 'New request', exact: true });
    expect((await rect(input)).width, 'the phone input is no longer squeezed by four buttons').toBeGreaterThanOrEqual(280);
    expect((await rect(form)).height).toBeLessThanOrEqual(112);
    expect((await rect(form)).bottom).toBeLessThanOrEqual(844);
    expect(await page.locator('.stage').evaluate(el => el.getBoundingClientRect().height), 'the composer leaves the board readable').toBeGreaterThanOrEqual(600);
    for (const name of ['Attach an image', 'Dictate', 'Write', 'Send']) {
      const button = form.getByRole('button', { name, exact: true });
      await expect(button).toBeVisible();
      const box = await rect(button);
      expect(Math.min(box.width, box.height), name).toBeGreaterThanOrEqual(44);
    }
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);

    await page.locator(`[data-turn="${task}"] a`).first().click();
    const conversation = pane(page);
    await expect(conversation).toBeVisible();
    const convInput = conversation.getByRole('textbox', { name: 'Message', exact: true });
    expect((await rect(convInput)).width, 'the conversation input also takes a full row').toBeGreaterThanOrEqual(280);
    const convForm = conversation.locator('form.composer');
    expect((await rect(convForm)).height).toBeLessThanOrEqual(112);
    for (const name of ['Attach an image', 'Dictate', 'Write', 'Send']) {
      const button = conversation.getByRole('button', { name, exact: true });
      await expect(button).toBeVisible();
      const box = await rect(button);
      expect(Math.min(box.width, box.height), name).toBeGreaterThanOrEqual(44);
    }
    expect(await conversation.locator('.pane-body').evaluate(el => el.getBoundingClientRect().height), 'the conversation remains readable').toBeGreaterThanOrEqual(300);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);

    const before = (await f.state()).comments.length;
    await convInput.fill('Kept for sending');
    await conversation.getByRole('button', { name: 'Write', exact: true }).tap();
    await expect(conversation.getByRole('group', { name: 'Written message', exact: true })).toContainText('Kept for sending');
    expect((await f.state()).comments.length, 'Write does not post').toBe(before);
    await conversation.getByRole('button', { name: 'Send', exact: true }).tap();
    await expect.poll(async () => (await f.state()).comments.some(c => c.body === 'Kept for sending')).toBe(true);
  } finally { await f.close(); }
});

test('a single same-title task shows its title once, keeps the waiting reason, and opens goal and task', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    const { mission, task } = await goalWithOneSameTitleTask(f, 'Phone layout   fits', 'Phone layout fits', 'overlord');
    await openHome(page, f);
    const card = page.locator(`main [data-goal="${mission}"]`);
    await expect(card).toBeVisible();
    const title = card.locator('.title');
    await expect(title).toHaveCount(1);
    await expect(title).toHaveText('Phone layout   fits');
    const row = card.locator(`[data-turn="${task}"]`);
    await expect(row).toHaveAttribute('data-state', 'waiting');
    await expect(row.locator('.why')).toContainText('Wait for the gate');
    await expect(row).not.toContainText('Phone layout fits');
    const openTask = row.getByRole('link', { name: 'Open task: Phone layout fits in overlord', exact: true });
    await expect(openTask).toBeVisible();
    await expect(openTask).toContainText('Open task in overlord');
    await expect(title).toHaveAttribute('href', new RegExp(`mission(:|%3A)${mission}$`));
    await expect(openTask).toHaveAttribute('href', new RegExp(`/${task}$`));

    await openTask.click();
    await expect(page).toHaveURL(new RegExp(`/${task}$`));
    await expect(pane(page)).toBeVisible();
    await page.goto(`${f.origin}/agent-company/`);
    await f.whole(page);
    await page.locator(`main [data-goal="${mission}"] .title`).click();
    await expect(page).toHaveURL(new RegExp(`mission(:|%3A)${mission}$`));
  } finally { await f.close(); }
});

test('a goal with two tasks and a same-title row without a task thread keep their task titles', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    const { thread, mission } = await goalWithOneSameTitleTask(f, 'Many tasks', 'Many tasks');
    await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title: 'Another task', requirements: '1. It also fits.', consumer: 'fixture-claude', session: null });
    await openHome(page, f);
    const card = page.locator(`main [data-goal="${mission}"]`);
    await expect(card.locator('[data-turn]').first()).toContainText('Many tasks');
    await expect(card.getByRole('link', { name: /^Open task/ })).toHaveCount(0);
    await card.locator('button.counts').tap();
    await expect(card.locator('[data-turn]')).toHaveCount(2);
    await expect(card.locator('[data-turn]').nth(1)).toContainText('Another task');
    await expect(card.getByRole('link', { name: /^Open task/ })).toHaveCount(0);
  } finally { await f.close(); }
});

test('a same-title row without a task thread keeps its title instead of a false Open task link', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    await page.route('**/api/state*', async route => {
      const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
      const state = await response.json();
      if (Array.isArray(state.goals)) state.goals.push({
        mission: 'ws-nothread-mission', repository: 'ac', title: 'Threadless title', closed: false, met: 0, dropped: 0, untouched: false,
        work: [{ task: 'ws-nothread-task', repository: 'overlord', title: 'Threadless title', judge: 'main', phase: 'reported', label: 'Waiting', standing: 'Waiting', undecided: false, conditions: [], since: '2026-12-29T00:00:00Z' }],
      });
      await route.fulfill({ response, json: state, headers: { ...response.headers(), etag: '' } });
    });
    await openHome(page, f);
    const card = page.locator('main [data-goal="ws-nothread-mission"]');
    await expect(card).toBeVisible();
    const row = card.locator('[data-turn="ws-nothread-task"]');
    await expect(row).toContainText('Threadless title in\u00a0overlord');
    await expect(card.getByRole('link', { name: /^Open task/ })).toHaveCount(0);
  } finally { await f.closeRouted(page); }
});

test('a same-title task whose question is on another conversation shows the question destination, not Open task', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    const { thread, mission, task } = await goalWithOneSameTitleTask(f, 'Phone layout fits', 'Phone layout fits', 'overlord');
    const first = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which part should go first?', options: ['Yes'], respondent: 'commander', affects: [{ kind: 'task', id: task }], supersedes: null });
    await openHome(page, f);
    const card = page.locator(`main [data-goal="${mission}"]`);
    await expect(card).toBeVisible();
    const row = card.locator(`[data-turn="${task}"]`);
    await expect(row).toHaveAttribute('data-state', 'undecided');
    const question = row.getByRole('link', { name: 'Open question: Phone layout fits in overlord', exact: true });
    await expect(question).toBeVisible();
    await expect(question).toHaveText('Open question in overlord ↗');
    await expect(row.getByRole('link', { name: /^Open task/ })).toHaveCount(0);
    await expect(row).not.toContainText('Phone layout fits');
    await expect(card.locator('.title')).toHaveText('Phone layout fits');
    await expect(question).toHaveAttribute('href', new RegExp(`/${thread}$`));
    await expect(question).not.toHaveAttribute('href', new RegExp(`/${task}$`));
    await question.click();
    await expect(page).toHaveURL(new RegExp(`/${thread}$`));
    await expect(page).not.toHaveURL(new RegExp(`/${task}$`));
    await expect(pane(page)).toContainText('Which part should go first?');

    await f.apply('commander', { operation: 'answer', thread, question: first.key, basis: first.result.response_basis, body: 'Yes' });
    await f.apply('fixture-codex', { operation: 'question', thread: task, basis: (await f.thread(task)).basis, body: 'Keep this task?', options: ['Yes'], respondent: 'commander', affects: [{ kind: 'task', id: task }], supersedes: null });
    await page.goto(`${f.origin}/agent-company/`);
    await f.whole(page);
    const second = page.locator(`main [data-goal="${mission}"]`);
    await expect(second).toBeVisible();
    const own = second.locator(`[data-turn="${task}"]`);
    await expect(own).toHaveAttribute('data-state', 'undecided');
    const openTask = own.getByRole('link', { name: 'Open task: Phone layout fits in overlord', exact: true });
    await expect(openTask).toBeVisible();
    await expect(openTask).toHaveText('Open task in overlord ↗');
    await expect(own.getByRole('link', { name: /^Open question/ })).toHaveCount(0);
    await expect(openTask).toHaveAttribute('href', new RegExp(`/${task}$`));
    await openTask.click();
    await expect(page).toHaveURL(new RegExp(`/${task}$`));
    await expect(pane(page)).toBeVisible();
  } finally { await f.close(); }
});
});
