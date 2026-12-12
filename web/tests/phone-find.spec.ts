import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { started, open, pane, shot } from './comment-fixture.ts';

for (const trial of ['board tap', 'conversation reopen'] as const) {
  test(`writing keeps focus out of Find on a ${trial}`, async ({ browser }, info) => {
    const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
    const page = await context.newPage();
    await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
    const f = await started(page);
    try {
      const board = trial === 'board tap';
      const menu = page.getByRole('button', { name: 'Boards and decisions', exact: true });
      const toggle = () => menu.evaluate(button => (button as HTMLButtonElement).click());
      const find = page.getByRole('textbox', { name: 'Find a conversation' });
      if (!board) {
        await menu.tap();
        await find.tap();
        await expect(find).toBeFocused();
        await find.fill('Alpha');
        await menu.tap();
        await open(page, 'Alpha plan');
      }
      const form = board ? await f.fresh(page) : pane(page);
      const draft = form.getByRole('textbox', { name: board ? 'New post-it' : 'Message', exact: true });
      const keys = form.getByRole('group', { name: 'Virtual keyboard' });
      const events = await page.evaluateHandle(() => {
        const log = { focus: [] as string[], touches: [] as string[] };
        document.addEventListener('focusin', e => {
          const el = e.target as Element;
          log.focus.push(el.getAttribute('aria-label') ?? el.tagName);
        }, true);
        document.addEventListener('touchstart', e => {
          const el = e.target as Element;
          const button = el.closest('button');
          const label = button?.getAttribute('aria-label') || button?.textContent?.trim() || el.tagName;
          log.touches.push((el.closest('[aria-label="Virtual keyboard"]') ? 'keyboard ' : '') + label);
        }, true);
        return log;
      });
      if (board) {
        await form.getByLabel('Attach images', { exact: true }).setInputFiles({
          name: 'draft.png', mimeType: 'image/png', buffer: await page.screenshot(),
        });
        await expect(form.locator('.thumb img')).toBeVisible();
      }
      await draft.tap();
      await expect(keys).toBeVisible();
      for (const name of ['ㅎ', 'ㅏ']) await keys.getByRole('button', { name, exact: true }).tap();
      await expect(draft).toHaveValue('하');
      await expect(menu).toHaveAttribute('aria-pressed', 'false');
      const prefix = board ? 'board' : 'conversation';
      await shot(page, info, prefix + '-typing');
      if (board) {
        await events.evaluate(log => { log.touches.length = 0; });
        const rect = await menu.boundingBox();
        if (!rect) throw new Error('Missing menu button');
        await page.touchscreen.tap(rect.x + rect.width / 2, rect.y + rect.height / 2);
      } else {
        // Deliberately bypass hit testing to isolate focus restoration on menu open.
        await toggle();
        await expect(menu).toHaveAttribute('aria-pressed', 'true');
        await expect(find).toBeVisible();
      }
      await page.waitForTimeout(600);
      await shot(page, info, prefix + (board ? '-tap' : '-reopen'));
      const state = await page.evaluate(log => ({
        log, active: document.activeElement?.getAttribute('aria-label') ?? document.activeElement?.tagName,
        open: document.querySelector('.side .narrow')?.getAttribute('aria-pressed'),
        search: document.querySelector<HTMLInputElement>('input[aria-label="Find a conversation"]')?.value,
      }), events);
      const text = await draft.inputValue();
      console.log(browser.browserType().name(), browser.version(), trial, state, text);
      expect(state.log.focus).not.toContain('Find a conversation');
      expect(state.active).not.toBe('Find a conversation');
      expect(state.open).toBe(board ? 'false' : 'true');
      expect(state.search).toBe(board ? undefined : 'Alpha');
      if (board) {
        expect(state.log.touches).toEqual([expect.stringMatching(/^keyboard /)]);
        // A covered button can line up with a consonant that completes the syllable.
        expect(text.normalize('NFD').startsWith('하'.normalize('NFD'))).toBe(true);
        await expect(draft).toBeFocused();
        await toggle();
        await expect(find).toBeVisible();
        await expect(find).toHaveValue('');
        expect((await events.jsonValue()).focus).not.toContain('Find a conversation');
      } else {
        expect(text).toBe('하');
        await toggle();
        await expect(menu).toHaveAttribute('aria-pressed', 'false');
        await shot(page, info, 'conversation-closed');
        await expect(draft).toBeFocused();
        await expect(draft).toHaveValue('하');
        expect((await events.jsonValue()).focus).not.toContain('Find a conversation');
      }
    } finally { await context.close(); await f.close(); }
  });
}

test.describe('first screen', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  for (const theme of ['light', 'dark'] as const) test(`standalone ${theme} keeps the full Boards menu and request dock clear of the system bars`, async ({ page, browserName }, info) => {
    await page.emulateMedia({ colorScheme: theme });
    await page.addInitScript(() => {
      Object.defineProperty(navigator, 'standalone', { value: true });
      // A stale visual viewport must not lift the on-page keyboard.
      Object.defineProperty(window, 'visualViewport', { value: Object.assign(new EventTarget(), { height: 644, offsetTop: 47, scale: 1 }) });
      localStorage.setItem('overlord:vkb:lang', 'ko');
    });
    const f = new Fixture();
    try {
      await f.start();
      for (let i = 1; i <= 8; i++) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Review the next change on the board · ' + i, session: 'fixture-codex' });
      const areas = Array.from({ length: 23 }, (_, i) => ({
        key: 'area:review-' + i, kind: 'area', repository: 'ac', title: 'Review area ' + (i + 1), threads: [], goals: [], readings: [],
      }));
      await page.route('**/api/state', async route => {
        const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
        const data = await response.json();
        await route.fulfill({ response, json: { ...data, overlord: f.origin, boards: { ...data.boards, list: [...areas, ...data.boards.list] } }, headers: { ...response.headers(), etag: '' } });
      });
      await f.connect(page);
      await page.evaluate(() => {
        document.documentElement.style.setProperty('--st', '47px');
        document.documentElement.style.setProperty('--sb', '34px');
      });
      const toolbar = page.getByRole('toolbar', { name: 'Views' });
      const stage = page.locator('.stage');
      const form = stage.getByRole('form', { name: 'New request composer' });
      const field = form.getByRole('textbox', { name: 'New request' });
      await form.getByLabel('Attach images', { exact: true }).setInputFiles({
        name: 'capture.png', mimeType: 'image/png', buffer: await page.screenshot({ clip: { x: 0, y: 0, width: 160, height: 130 } }),
      });
      await expect(form.locator('.thumb img')).toBeVisible();
      await field.tap();
      const row = form.locator('.vkb-bottom');
      await expect(row).toBeVisible();
      await stage.evaluate(el => el.scrollTo(0, 390));
      await expect.poll(() => stage.evaluate(el => el.scrollTop)).toBeGreaterThan(300);
      await page.waitForTimeout(550); // Allow the final iOS focus adjustment to run.
      await shot(page, info, browserName + '-' + theme + '-request');
      await expect(field).toBeFocused();
      expect(await stage.evaluate(el => el.getBoundingClientRect().top)).toBeGreaterThanOrEqual(47);
      expect(await form.evaluate(el => el.getBoundingClientRect().bottom)).toBe(844);
      expect(await row.evaluate(el => Math.round(el.getBoundingClientRect().bottom))).toBe(802);
      expect(await stage.evaluate(el => el.getBoundingClientRect().bottom)).toBeLessThanOrEqual((await form.boundingBox())!.y + 1);
      expect(await page.evaluate(() => scrollY)).toBe(0);
      await form.locator('.keyboard-toggle').tap();

      const tap = async (name: string) => {
        await toolbar.getByRole('button', { name, exact: true }).tap();
        return toolbar.locator('button[aria-pressed=true]').evaluateAll(items => items.map(el => el.getAttribute('aria-label')));
      };
      const width = (await stage.boundingBox())!.width;
      const heading = page.getByRole('heading', { name: 'Main links', exact: true });
      await stage.evaluate(el => el.scrollTo(0, 0));
      expect(await tap('Main links')).toEqual(['Main links']);
      await expect(heading).toBeInViewport({ ratio: 1 });
      const behind = await stage.evaluate(el => el.scrollTop);
      expect(await tap('Terminals')).toEqual(['Terminals']);
      expect(await tap('Terminals')).toEqual(['Boards and decisions']);
      const list = page.locator('.side.menu .list');
      await list.evaluate(el => el.scrollTo(0, el.scrollHeight));
      expect(await list.evaluate(el => el.scrollTop)).toBeGreaterThan(100);
      await shot(page, info, browserName + '-' + theme + '-boards');
      expect((await stage.boundingBox())!.width).toBe(width);
      expect(await stage.evaluate(el => el.scrollTop)).toBe(behind);
      await expect(page.locator('[role="tooltip"]:visible')).toHaveCount(0);
      expect(width).toBeGreaterThan(300);
      await expect(stage).toHaveAttribute('inert', '');
      expect(await toolbar.evaluate(el => el.getBoundingClientRect().bottom)).toBe(844);
      expect(await toolbar.getByRole('button', { name: 'Settings' }).evaluate(el => el.getBoundingClientRect().bottom)).toBe(810);
      expect(await page.evaluate(() => {
        const menu = document.querySelector('.side.menu')!;
        return [8, 220, 500, 830].every(y => [12, 80, 370].every(x => menu.contains(document.elementFromPoint(x, y))));
      })).toBe(true);
      expect(await tap('Main links')).toEqual(['Main links']);
      await expect(heading).toBeInViewport({ ratio: 1 });
      await expect(field).not.toBeFocused();
      await expect(page.locator('body')).not.toHaveClass(/\bkb\b/);
      expect(await tap('Boards and decisions')).toEqual(['Boards and decisions']);
      expect(await tap('Boards and decisions')).toEqual([]);
      await expect(form.locator('.thumb img')).toBeVisible();
      expect(await page.evaluate(() => scrollY)).toBe(0);
    } finally { await f.close(); }
  });
});
