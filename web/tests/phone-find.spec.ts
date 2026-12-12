import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { started, open, pane, shot } from './comment-fixture.ts';
import { afterLayout, blurOnNotice, growThumbnailOnReload, readingPosition } from './release-fixture.ts';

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
      const native = window.matchMedia.bind(window);
      window.matchMedia = query => native(query === '(display-mode: standalone)' ? 'all' : query);
      localStorage.setItem('overlord:vkb:lang', 'ko');
    });
    // Supply the system insets before first layout, including direct env() consumers.
    await page.route('**/*.css', async route => {
      const response = await route.fetch();
      const body = (await response.text()).replace(/env\(safe-area-inset-(top|bottom)(?:,[^)]*)?\)/g,
        (_, edge) => edge === 'top' ? '47px' : '34px');
      await route.fulfill({ response, body });
    });
    const f = new Fixture();
    try {
      await f.start();
      for (let i = 1; i <= 8; i++) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Review the next change on the board · ' + i, session: 'fixture-codex' });
      const thread = f.show().comments[0].thread;
      await f.enroll();
      await f.frame(thread);
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Earlier discussion.\n'.repeat(35) });
      await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: 'Review the whole page?', options: ['Review now', 'Later'], respondent: 'commander', affects: [], supersedes: null });
      await page.route('**/api/quotas', route => route.fulfill({ json: {
        updated_at: Date.now(),
        accounts: ['codex', 'codex', 'claude'].map((provider, i) => ({
          id: String(i), provider, updated_at: Date.now(), windows: [{ label: '7d', remaining: i * 40, resets_at: null }],
        })),
      } }));
      const areas = Array.from({ length: 23 }, (_, i) => ({
        key: 'area:review-' + i, kind: 'area', repository: 'ac', title: 'Review area ' + (i + 1), threads: [], goals: [], readings: [],
      }));
      await page.route('**/api/state', async route => {
        const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
        const data = await response.json();
        Object.assign(data.threads[0].status, { also_needs_me: true, label: 'Awaiting judgement' });
        await route.fulfill({ response, json: { ...data, overlord: f.origin, boards: { ...data.boards, list: [...areas, ...data.boards.list] } }, headers: { ...response.headers(), etag: '' } });
      });
      await f.connect(page);
      await expect(page.locator('meta[name=viewport]')).toHaveAttribute('content', /viewport-fit=cover/);
      await expect(page.locator('html')).toHaveCSS('--st', '47px');
      await expect(page.locator('html')).toHaveCSS('--sb', '34px');
      expect(await page.evaluate(() => [innerHeight, visualViewport?.height, visualViewport?.offsetTop])).toEqual([844, 844, 0]);
      const resize = (height: number, offsetTop = 0) => page.evaluate(([height, offsetTop]) => {
        const view = window.visualViewport!;
        Object.defineProperties(view, { height: { configurable: true, value: height }, offsetTop: { configurable: true, value: offsetTop } });
        view.dispatchEvent(new Event('resize'));
      }, [height, offsetTop]);
      const toolbar = page.getByRole('toolbar', { name: 'Views' });
      const stage = page.locator('.stage');
      const form = stage.getByRole('form', { name: 'New request composer' });
      const field = form.getByRole('textbox', { name: 'New request' });
      const tap = async (name: string) => {
        await toolbar.getByRole('button', { name, exact: true }).tap();
        return toolbar.locator('button[aria-pressed=true]').evaluateAll(items => items.map(el => el.getAttribute('aria-label')));
      };
      const width = (await stage.boundingBox())!.width;
      const heading = page.getByRole('heading', { name: 'Links', exact: true });
      const openBoardsFromLinks = async () => {
        await stage.evaluate(el => el.scrollTo(0, 0));
        expect(await tap('Links')).toEqual(['Links']);
        await expect(heading).toBeInViewport({ ratio: 1 });
        expect(await tap('Terminals')).toEqual(['Terminals']);
        expect(await tap('Terminals')).toEqual(['Boards and decisions']);
      };
      // Links has no decisions. Exercise the covered Links path separately from
      // the status line under the menu on the board.
      await openBoardsFromLinks();
      await expect(stage.locator('[data-also]')).toHaveCount(0);
      expect(await tap('Links')).toEqual(['Links']);
      await expect(heading).toBeInViewport({ ratio: 1 });
      expect(await tap('Links')).toEqual([]);
      await expect(field).toBeVisible();
      const behind = await stage.evaluate(el => el.scrollTop);
      expect(await tap('Boards and decisions')).toEqual(['Boards and decisions']);
      const list = page.locator('.side.menu .list');
      await list.evaluate(el => el.scrollTo(0, el.scrollHeight));
      expect(await list.evaluate(el => el.scrollTop)).toBeGreaterThan(100);
      await page.evaluate(() => window.scrollTo(0, 148));
      expect(await page.evaluate(() => scrollY)).toBe(0);
      const capture = await shot(page, info, browserName + '-' + theme + '-boards');
      const label = stage.locator('[data-also] b').first();
      await expect(label).toHaveText('Awaiting judgement');
      const lines = () => label.evaluate(el => {
        const range = document.createRange();
        range.selectNodeContents(el);
        return range.getClientRects().length;
      });
      expect(await lines()).toBe(1);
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

      // Find can raise the system keyboard. Its dismissal can precede viewport recovery.
      const find = page.getByRole('textbox', { name: 'Find a conversation' });
      await find.tap();
      await resize(542);
      await expect(page.locator('body')).toHaveClass(/\bkb\b/);
      expect(await toolbar.evaluate(el => el.getBoundingClientRect().bottom)).toBe(542);
      expect(await lines()).toBe(1);
      await find.blur();
      expect(await toolbar.evaluate(el => el.getBoundingClientRect().bottom)).toBe(844);
      await resize(844);
      await tap('Home');
      await form.getByLabel('Attach images', { exact: true }).setInputFiles({
        name: 'boards.png', mimeType: 'image/png', buffer: capture,
      });
      await expect(form.locator('.thumb img')).toBeVisible();
      await field.tap();
      const row = form.locator('.vkb-bottom');
      await expect(row).toBeVisible();
      await expect(field).toBeFocused();
      await expect(field).toHaveAttribute('inputmode', 'none');
      expect(await form.evaluate(el => el.getBoundingClientRect().bottom)).toBe(844);
      await page.evaluate(() => window.scrollTo(0, 390));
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
      expect(await form.evaluate(el => [12, 195, 370].every(x => el.contains(document.elementFromPoint(x, 830))))).toBe(true);
      const tokens = toolbar.getByRole('button', { name: 'Tokens' });
      const table = page.locator('.token-row .tokens');
      await field.fill('Review the page');
      const place = await stage.evaluate(el => el.scrollTop);
      await tokens.tap();
      await expect(field).toBeFocused();
      await expect(table).toBeInViewport({ ratio: 1 });
      expect((await table.boundingBox())!.y).toBe(47);
      const quotaPixels = await table.screenshot();
      expect((await stage.boundingBox())!.height).toBeGreaterThan(0);
      expect(await row.evaluate(el => Math.round(el.getBoundingClientRect().bottom))).toBe(802);
      await tokens.tap();
      await expect(field).toHaveValue('Review the page');
      expect(await stage.evaluate(el => el.scrollTop)).toBe(place);
      // A delayed resize from a system keyboard must not lift the on-page keys.
      await resize(674);
      expect(await form.evaluate(el => el.getBoundingClientRect().bottom)).toBe(844);
      await resize(644, 47);
      await expect(page.locator('body')).not.toHaveClass(/\bkb\b/);
      expect(await form.evaluate(el => el.getBoundingClientRect().bottom)).toBe(844);
      await form.locator('.keyboard-toggle').tap();

      // Reopen with the draft attached and check focus recovery.
      await openBoardsFromLinks();
      expect(await tap('Links')).toEqual(['Links']);
      await expect(heading).toBeInViewport({ ratio: 1 });
      await expect(field).toHaveCount(0);
      await expect(page.locator('input:focus, textarea:focus')).toHaveCount(0);
      await expect(page.locator('body')).not.toHaveClass(/\bkb\b/);
      expect(await tap('Boards and decisions')).toEqual(['Boards and decisions']);
      expect(await tap('Boards and decisions')).toEqual([]);
      await expect(form.locator('.thumb img')).toBeVisible();
      await expect(field).not.toBeFocused();
      await expect(page.locator('body')).not.toHaveClass(/\bkb\b/);
      expect(await page.evaluate(() => scrollY)).toBe(0);

      await page.locator('.decision .grounds').first().tap();
      const opinion = pane(page).getByLabel('Your answer', { exact: true });
      await opinion.tap();
      const bottom = pane(page).locator('.vkb-bottom');
      await expect(bottom).toBeVisible();
      const behindPane = await stage.evaluate(el => el.scrollTop);
      await tokens.tap();
      await expect(table).toBeInViewport({ ratio: 1 });
      // An inert composer can still paint over the table without intercepting taps.
      expect((await table.screenshot()).equals(quotaPixels)).toBe(true);
      await expect(opinion).toBeFocused();
      await expect(opinion).toBeInViewport({ ratio: 1 });
      await expect(pane(page).getByRole('button', { name: 'Hide keyboard', exact: true })).toBeInViewport({ ratio: 1 });
      await expect(pane(page).getByRole('button', { name: 'Send answer ↗' })).toBeInViewport({ ratio: 1 });
      expect(await bottom.evaluate(el => Math.round(el.getBoundingClientRect().bottom))).toBe(802);
      const reader = pane(page).locator('.pane-body');
      const before = await reader.evaluate(el => el.scrollTop);
      await reader.evaluate(el => el.scrollBy(0, -80));
      await expect.poll(() => reader.evaluate(el => el.scrollTop)).toBeLessThan(before - 40);
      expect(await stage.evaluate(el => el.scrollTop)).toBe(behindPane);
      expect(await page.evaluate(() => scrollY)).toBe(0);
      await tokens.tap();
      await pane(page).locator('.vkb-letters button').first().tap();
      await expect(opinion).not.toHaveValue('');
      await tokens.tap();
      expect(await tap('Links')).toEqual(['Links']);
      await expect(heading).toBeInViewport({ ratio: 1 });
      await expect(page.locator('.token-row, .pane, .vkb, .workspace .composer')).toHaveCount(0);
    } finally { await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });
});

for (const [width, trial] of [[390, ''], [390, 'scrolling'], [1280, ''], [1280, 'near-bottom']] as const) test.describe(`client release at ${width}${trial && ` ${trial}`}`, () => {
  const phone = width === 390;
  test.use({ viewport: { width, height: phone ? 844 : 800 }, isMobile: phone, hasTouch: phone });

  test('a release change waits for editing and restores the reading position and unsent image', async ({ page }, info) => {
    if (phone) await page.addInitScript(() => {
      Object.defineProperty(navigator, 'standalone', { value: true });
      const native = window.matchMedia.bind(window);
      window.matchMedia = query => native(query === '(display-mode: standalone)' ? 'all' : query);
    });
    const f = await started(page);
    try {
      const before = (await (await page.request.get(f.origin + '/agent-company/_app/version.json')).json()).version;
      expect(before).toMatch(/^[a-f0-9]{40}$/);
      const thread = f.show().comments[0].thread;
      await f.apply('commander', { operation: 'comment', thread, body: 'Reading\n'.repeat(100) });
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await open(page, 'Alpha plan');
      const box = pane(page).locator('.pane-body');
      const field = pane(page).getByLabel('Message', { exact: true });
      const notice = page.getByText('New version ready', { exact: true });
      const shotFile = { name: 'before.png', mimeType: 'image/png', buffer: await page.screenshot() };
      await pane(page).getByLabel('Attach images', { exact: true }).setInputFiles(shotFile);
      await expect(pane(page).locator('.thumb img')).toBeVisible();
      await field.fill('Still writing');
      await expect.poll(() => box.evaluate(el => el.scrollHeight)).toBeGreaterThan(1000);
      await afterLayout(page);
      // Match the live bottom before the test thumbnail grows from 20 to 56 px.
      const target = trial === 'near-bottom' ? await box.evaluate(el => el.scrollHeight - el.clientHeight - 36) : 186;
      await box.evaluate((el, y) => el.scrollTop = y, target);
      const original = await readingPosition(page, box);
      expect(original.scroll).toBe(target);
      const url = page.url();
      let changed = true;
      let navigations = 0;
      page.on('request', request => { if (request.isNavigationRequest() && request.frame() === page.mainFrame()) { changed = false; navigations++; } });
      await page.route('**/_app/version.json', route => changed
        ? route.fulfill({ json: { version: 'a'.repeat(40) } })
        : route.continue());
      await expect(notice).toBeVisible({ timeout: 6000 });
      await expect(field).toBeFocused();
      await shot(page, info, `release-${width}-editing${trial && `-${trial}`}`);
      changed = false;
      await page.evaluate(() => window.dispatchEvent(new Event('pageshow')));
      await expect(notice).toHaveCount(0);
      expect(navigations).toBe(0);
      expect(await readingPosition(page, box)).toEqual(original);
      changed = true;
      if (phone) {
        const moving = trial === 'scrolling';
        if (moving) {
          await box.evaluate(el => el.scrollTop = el.scrollHeight);
          await afterLayout(page);
        }
        await blurOnNotice(field, moving ? original.scroll : undefined);
      } else {
        await growThumbnailOnReload(page);
        await page.evaluate(() => window.dispatchEvent(new Event('online')));
        await expect(notice).toBeVisible();
        expect((await readingPosition(page, box)).scroll).toBeGreaterThan(original.scroll);
        await field.blur();
      }
      await expect.poll(() => navigations).toBe(1);
      await expect(field).toHaveValue('Still writing');
      await expect(pane(page).locator('.thumb img')).toBeVisible();
      await expect(pane(page).locator('.thumb')).toHaveCSS('height', '56px');
      if (!phone) await expect(pane(page).locator('.thumb')).toHaveAttribute('style', /height: 56px/);
      await expect(page).toHaveURL(url);
      expect(await readingPosition(page, box)).toEqual(original);
      await field.fill('Send once');
      changed = true;
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await expect(notice).toBeVisible();
      await page.route('**/api/commands', async route => {
        await page.waitForTimeout(350);
        expect(navigations).toBe(1);
        await route.continue();
      });
      const send = pane(page).locator('button.send');
      if (phone) await send.tap(); else await send.click();
      await expect.poll(() => navigations).toBe(2);
      await expect(field).toHaveValue('');
      expect(f.show().comments.filter(c => c.body === 'Send once').map(c => c.images[0].client_release)).toEqual([before]);
    } finally { await f.close(); }
  });
});

test('a failed version check retries, and a new edit during a slow check protects the Settings form', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const f = await started(page);
  try {
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const reason = page.getByPlaceholder('Why this limit');
    const notice = page.getByText('New version ready', { exact: true });
    const wake = () => page.evaluate(() => window.dispatchEvent(new Event('pageshow')));
    const manifest = '**/_app/version.json';
    await page.route(manifest, route => route.fulfill({ status: 503 }), { times: 1 });
    const failed = page.waitForResponse(response => response.url().endsWith('version.json') && response.status() === 503);
    await wake();
    await failed;
    await expect(notice).toHaveCount(0);
    let finish!: () => void;
    const delayed = new Promise<void>(done => finish = done);
    await page.route(manifest, async route => {
      await delayed;
      await route.fulfill({ json: { version: 'b'.repeat(40) } });
    });
    const checking = page.waitForRequest(manifest);
    await wake();
    await checking;
    await reason.fill('More room for the next goal');
    finish();
    await expect(notice).toBeVisible();
    await expect(reason).toBeFocused();
    expect(await notice.evaluate(el => {
      const r = el.getBoundingClientRect();
      return el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
    })).toBe(true);
    let loads = 0;
    page.on('load', () => loads++);
    await reason.blur();
    const response = page.waitForResponse(manifest);
    await wake();
    await response;
    await page.waitForTimeout(150);
    expect(loads).toBe(0);
    await expect(reason).toHaveValue('More room for the next goal');
    await page.getByPlaceholder('Why this schedule').fill('Set review time');
    const saved = page.waitForResponse('**/api/commands');
    await page.getByRole('button', { name: 'Save schedule' }).click();
    expect((await saved).ok()).toBe(true);
    await page.waitForTimeout(400);
    expect(loads).toBe(0);
    await expect(reason).toHaveValue('More room for the next goal');
    const reload = page.waitForEvent('load');
    await page.getByRole('button', { name: 'Close', exact: true }).click();
    await reload;
    await expect(notice).toBeVisible();
    for (let i = 0; i < 2; i++) {
      const response = page.waitForResponse(manifest);
      await wake();
      await response;
    }
    await page.waitForTimeout(250);
    expect(loads).toBe(1);
    await page.unroute(manifest);
    await wake();
    await expect(notice).toHaveCount(0);
    await expect(page.locator('.stage')).toBeVisible();
  } finally { await f.close(); }
});

test('an open written edit and a pending conversation change both defer reload', async ({ page }) => {
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    const form = pane(page).getByRole('form', { name: 'Message composer' });
    await form.getByLabel('Message', { exact: true }).fill('First draft');
    await form.getByRole('button', { name: 'Write', exact: true }).click();
    await form.getByRole('button', { name: 'Edit', exact: true }).click();
    const edit = form.getByLabel('Edit written message', { exact: true });
    await edit.fill('Final draft');
    const manifest = '**/_app/version.json';
    await page.route(manifest, route => route.fulfill({ json: { version: 'c'.repeat(40) } }));
    const wake = () => page.evaluate(() => window.dispatchEvent(new Event('pageshow')));
    await wake();
    await expect(page.getByText('New version ready')).toBeVisible();
    await edit.blur();
    await wake();
    await page.waitForTimeout(200);
    await expect(edit).toHaveValue('Final draft');
    const loaded = page.waitForEvent('load');
    await form.getByRole('button', { name: 'Save', exact: true }).click();
    await loaded;
    await page.unroute(manifest);
    await wake();
    await expect(form.getByText('Final draft')).toBeVisible();
    await expect(page.getByText('New version ready')).toHaveCount(0);
    let release!: () => void;
    const waiting = new Promise<void>(done => release = done);
    await page.route('**/api/conversation-fold', async route => { await waiting; await route.continue(); });
    const done = page.getByRole('button', { name: 'Done', exact: true });
    await done.click();
    await expect(done).toHaveAttribute('aria-busy', 'true');
    await page.route(manifest, route => route.fulfill({ json: { version: 'd'.repeat(40) } }));
    await wake();
    await expect(page.getByText('New version ready')).toBeVisible();
    await expect(done).toHaveAttribute('aria-busy', 'true');
    const response = page.waitForResponse('**/api/conversation-fold');
    release();
    expect((await response).ok()).toBe(true);
    await expect(page.getByRole('button', { name: 'Reopen', exact: true })).toBeVisible();
  } finally { await f.close(); }
});
