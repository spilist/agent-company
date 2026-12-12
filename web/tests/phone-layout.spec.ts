import { test, expect } from '@playwright/test';
import { started, open, pane, message } from './comment-fixture.ts';
import { Fixture } from './workspace-fixture.ts';

test('the rail shows only the buttons of its own width', async ({ browser }) => {
  for (const [width, shown, absent] of [[390, 'Boards and decisions', 'Collapse the sidebar'], [1280, 'Collapse the sidebar', 'Boards and decisions']] as const) {
    const context = await browser.newContext({ viewport: { width, height: 844 }, colorScheme: 'light' });
    const page = await context.newPage();
    const f = await started(page);
    try {
      await expect(page.getByRole('button', { name: shown, exact: true })).toBeVisible();
      await expect(page.getByRole('button', { name: absent, exact: true })).toHaveCount(0);
    } finally { await context.close(); await f.close(); }
  }
});

/** iOS Safari zooms into any focused field under 16px, which offsets every later tap (the typos). */
test('every writing field is at least 16px on a phone', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  const f = await started(page);
  try {
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    const searchFs = await page.getByRole('textbox', { name: 'Find a conversation' }).evaluate((el) => getComputedStyle(el).fontSize);
    expect(Number.parseFloat(searchFs), 'Find a conversation must not zoom on focus').toBeGreaterThanOrEqual(16);
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await open(page, 'Alpha plan');
    await message(page).tap();
    const msgFs = await message(page).evaluate((el) => getComputedStyle(el).fontSize);
    expect(Number.parseFloat(msgFs), 'Message must not zoom on focus').toBeGreaterThanOrEqual(16);
  } finally { await context.close(); await f.close(); }
});

/** A coarse-pointer device wider than the phone breakpoint (tablet, small touch window) must also stay at 16px. */
test('composer stays at least 16px on a coarse pointer wider than 650px', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 700, height: 844 }, hasTouch: true });
  const page = await context.newPage();
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    const msgFs = await message(page).evaluate((el) => getComputedStyle(el).fontSize);
    expect(Number.parseFloat(msgFs), 'Message on a coarse pointer must not zoom on focus').toBeGreaterThanOrEqual(16);
  } finally { await context.close(); await f.close(); }
});

/** Writing across the 3s refresh and an arriving reply must keep the text, keep focus out of search, and show no stray syllable. */
test('writing keeps its text while the board refreshes', async ({ browser }) => {
  test.setTimeout(60000);
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const page = await context.newPage();
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    await message(page).tap();
    await pane(page).getByRole('button', { name: 'Toggle virtual keyboard' }).tap();
    const kbd = pane(page).getByRole('group', { name: 'Virtual keyboard' });
    await expect(kbd).toBeVisible();
    await kbd.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    await kbd.getByRole('button', { name: 'ㅏ', exact: true }).tap();
    await kbd.getByRole('button', { name: 'ㄴ', exact: true }).tap();
    await f.apply('fixture-codex', { operation: 'comment', thread: f.show().comments[0].thread, body: 'Main arrives while you type.' });
    await page.waitForTimeout(6500);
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

/** Installed PWA (stand-alone): the document scrolls by finger and keeps its place when a writing field is focused. */
test('installed PWA lets the document scroll and keeps its place on focus', async ({ browser }) => {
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
    const y = () => page.evaluate(() => Math.round(window.scrollY));
    try {
      const room = await page.evaluate(() => document.documentElement.scrollHeight - innerHeight);
      expect(room, 'level 0 has scroll room on a phone').toBeGreaterThan(400);
      await page.evaluate(() => window.scrollTo(0, 400));
      await page.evaluate(() => { const view = window.visualViewport as unknown as EventTarget; view.dispatchEvent(new Event('scroll')); view.dispatchEvent(new Event('resize')); });
      await page.waitForTimeout(500);
      const afterScript = await y();
      expect(afterScript, 'scripted scroll sticks in the installed PWA').toBeGreaterThanOrEqual(300);
      await page.evaluate(() => window.scrollTo(0, 0));
      await page.waitForTimeout(300);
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
      await page.evaluate(() => window.scrollTo(0, 0));
      await f.zoom(page); await open(page, 'Alpha plan');
      await page.evaluate(() => window.scrollTo(0, 400));
      await page.evaluate(() => { const view = window.visualViewport as unknown as EventTarget; view.dispatchEvent(new Event('scroll')); view.dispatchEvent(new Event('resize')); });
      await page.waitForTimeout(400);
      const baseline = await y();
      expect(baseline, 'the board is scrolled before the field is focused').toBeGreaterThan(100);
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
      const docked = await page.evaluate(() => {
        const field = document.querySelector('textarea[aria-label="Message"]');
        const r = field?.getBoundingClientRect();
        return { keyboard: getComputedStyle(document.documentElement).getPropertyValue('--keyboard').trim(), bottom: r ? Math.round(r.bottom) : null, visible: r ? r.bottom : null };
      });
      expect(Number.parseFloat(docked.keyboard), 'the keyboard zone is measured').toBeGreaterThan(0);
      expect(docked.visible, 'the focused field stays inside the visible viewport').toBeLessThanOrEqual(h - occluded + 8);
      await page.waitForTimeout(600);
      const afterOccluded = await y();
      expect(Math.abs(afterOccluded - baseline), 'the keyboard occlusion keeps the board place too').toBeLessThanOrEqual(10);
    } finally { await context.close(); await f.close(); }
  }
});

/** Installed PWA: WebKit reports a short visual viewport at rest; the bars must stay at the real bottom. */
test('installed PWA keeps its bars at the real bottom when no keyboard is up', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  await context.addInitScript(() => {
    const view = Object.assign(new EventTarget(), { height: innerHeight - 59, offsetTop: 59 });
    Object.defineProperty(window, 'visualViewport', { value: view });
    const native = window.matchMedia.bind(window);
    window.matchMedia = (query: string) => query === '(display-mode: standalone)' ? { matches: true, media: query, addEventListener: () => {}, removeEventListener: () => {}, onchange: null, addListener: () => {}, removeListener: () => {}, dispatchEvent: () => false } : native(query);
  });
  const page = await context.newPage();
  const f = await started(page);
  try {
    const rest = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--keyboard').trim());
    expect(rest, 'a 59px status-bar inset at rest is not a keyboard').toBe('0px');
    const bar = await page.evaluate(() => {
      const toolbar = document.querySelector('.side .toolbar');
      const r = toolbar ? toolbar.getBoundingClientRect() : null;
      return r ? Math.round(r.bottom) : null;
    });
    expect(bar).toBe(844);
    // A real keyboard-height occlusion with a system field focused must still dock the bars.
    await page.evaluate(() => {
      const view = window.visualViewport as unknown as { height: number; offsetTop: number };
      view.height = 544; view.offsetTop = 0;
      (window.visualViewport as unknown as EventTarget).dispatchEvent(new Event('resize'));
    });
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('textbox', { name: 'Find a conversation' }).tap();
    const occluded = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--keyboard').trim());
    expect(Number.parseFloat(occluded)).toBe(300);
  } finally { await context.close(); await f.close(); }
});

/** Writing must not hand focus to Find: search → close menu → type → reopen menu keeps focus out of search. */
test('reopening the menu while writing keeps focus out of Find', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  try {
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('textbox', { name: 'Find a conversation' }).tap();
    await page.getByRole('textbox', { name: 'Find a conversation' }).fill('Alpha');
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await open(page, 'Alpha plan');
    await message(page).tap();
    await pane(page).getByRole('button', { name: 'Toggle virtual keyboard' }).tap();
    const kbd = pane(page).getByRole('group', { name: 'Virtual keyboard' });
    await expect(kbd).toBeVisible();
    await kbd.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    await kbd.getByRole('button', { name: 'ㅏ', exact: true }).tap();
    await expect(message(page)).toHaveValue('하');
    // The covered hamburger cannot be hit by a normal tap; a scripted toggle must still not focus Find.
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).evaluate(el => (el as HTMLButtonElement).click());
    await page.waitForTimeout(500);
    const state = await page.evaluate(() => {
      const search = document.querySelector('input[aria-label="Find a conversation"]');
      const composer = document.querySelector('textarea[aria-label="Message"]') as HTMLTextAreaElement | null;
      return { focusedSearch: document.activeElement === search, value: composer?.value ?? null };
    });
    expect(state.focusedSearch, 'Find never takes focus while writing').toBe(false);
    expect(state.value).toContain('하');
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).evaluate(el => (el as HTMLButtonElement).click());
    await expect(message(page)).toHaveValue(/하/);
    await page.waitForTimeout(500);
    const closed = await page.evaluate(() => document.activeElement === document.querySelector('textarea[aria-label="Message"]'));
    expect(closed, 'closing the menu returns focus to the composer').toBe(true);
  } finally { await context.close(); await f.close(); }
});

/** While the board keyboard is up its fixed composer covers the hamburger, so a tap cannot open the menu over it. */
test('the board keyboard covers the menu button so typing cannot open Find', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  try {
    const form = await f.fresh(page);
    await form.getByRole('textbox', { name: 'New post-it' }).tap();
    await expect(form.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible();
    const hit = await page.evaluate(() => {
      const burger = document.querySelector('.side .narrow');
      if (!burger) return { covered: false };
      const r = burger.getBoundingClientRect();
      const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
      return { covered: at !== burger && !burger.contains(at as Node) };
    });
    expect(hit.covered, 'the floating bar must stay under the keyboard').toBe(true);
    const menu = await page.evaluate(() => document.querySelector('.side')?.className ?? '');
    expect(menu).not.toContain('menu');
  } finally { await context.close(); await f.close(); }
});

/** The narrow phone layout must not overflow or push its bar over the content. */
test('the phone board has no horizontal overflow or bar overlap', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  const f = await started(page);
  try {
    const layout = await page.evaluate(() => {
      const toolbar = document.querySelector('.side .toolbar');
      const tr = toolbar ? toolbar.getBoundingClientRect() : null;
      const stage = document.querySelector('.stage');
      const hit = stage ? Array.from(stage.querySelectorAll('a, button, h1, h2, p')).some((el) => {
        const r = (el as HTMLElement).getBoundingClientRect();
        if (!tr || r.width === 0 || r.height === 0) return false;
        return r.bottom > tr.top && r.top < tr.bottom && r.right > tr.left && r.left < tr.right;
      }) : false;
      return { overflow: document.documentElement.scrollWidth - window.innerWidth, toolbarBottom: tr ? Math.round(tr.bottom) : null, hit };
    });
    expect(layout.overflow).toBeLessThanOrEqual(0);
    expect(layout.toolbarBottom).toBeLessThanOrEqual(844);
    expect(layout.hit, 'the side bar must not cover board content').toBe(false);
  } finally { await context.close(); await f.close(); }
});
