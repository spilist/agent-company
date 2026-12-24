import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { standalone, started, open, pane, shot, afterLayout, blurOnNotice, growThumbnailOnReload, readingPosition } from './comment-fixture.ts';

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
      const keys = page.getByRole('group', { name: 'Virtual keyboard' });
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
      const railPoint = (await menu.boundingBox())!;
      await draft.tap();
      await expect(keys).toBeVisible();
      for (const name of ['ㅎ', 'ㅏ']) await keys.getByRole('button', { name, exact: true }).tap();
      await expect(draft).toHaveValue('하');
      await expect(menu).toHaveAttribute('aria-pressed', 'false');
      const prefix = board ? 'board' : 'conversation';
      await shot(page, info, prefix + '-typing');
      if (board) {
        await events.evaluate(log => { log.touches.length = 0; });
        // The old menu position now belongs to the left edge of the keyboard.
        await page.touchscreen.tap(railPoint.x + railPoint.width / 2, railPoint.y + railPoint.height / 2);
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
        // The old button position can line up with a consonant that completes the syllable.
        expect(text.normalize('NFD').startsWith('하'.normalize('NFD'))).toBe(true);
        await expect(draft).toBeFocused();
        await menu.tap();
        await expect(keys).toHaveCount(0);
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

for (const [width, reading] of [[390, 'scrolling'], [1280, 'near-bottom']] as const) test.describe(`client release while ${reading} at ${width}px`, () => {
  const phone = width === 390;
  test.use({ viewport: { width, height: phone ? 844 : 800 }, isMobile: phone, hasTouch: phone });

  test('a release change waits for editing and restores the reading position and unsent image', async ({ page }, info) => {
    if (phone) await page.addInitScript(() => {
      Object.defineProperty(navigator, 'standalone', { value: true });
      const native = window.matchMedia.bind(window);
      window.matchMedia = query => native(query === '(display-mode: standalone)' ? 'all' : query);
    });
    const f = await started(page, phone ? ['Alpha plan', 'Beta plan', 'Gamma plan'] : undefined);
    try {
      const before = (await (await page.request.get(f.origin + '/agent-company/_app/version.json')).json()).version;
      expect(before).toMatch(/^[a-f0-9]{40}$/);
      const thread = (await f.state()).comments[0].thread;
      await f.apply('commander', { operation: 'comment', thread, body: 'Reading\n'.repeat(100) });
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      const stage = page.locator('.stage'), boardAt = async () => { await afterLayout(page); return stage.evaluate(el => el.scrollTop); };
      if (phone) await stage.evaluate(el => { el.scrollTop = 120; });
      const board = await boardAt();
      if (phone) expect(board).toBe(120);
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
      const target = phone ? 186 : await box.evaluate(el => el.scrollHeight - el.clientHeight - 36);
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
      await shot(page, info, `release-${width}-editing-${reading}`);
      changed = false;
      await page.evaluate(() => window.dispatchEvent(new Event('pageshow')));
      await expect(notice).toHaveCount(0);
      expect(navigations).toBe(0);
      expect(await readingPosition(page, box)).toEqual(original);
      changed = true;
      if (phone) {
        await box.evaluate(el => el.scrollTop = el.scrollHeight);
        await afterLayout(page);
        await blurOnNotice(field, original.scroll);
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
      await expect(page).toHaveURL(url);
      expect(await readingPosition(page, box)).toEqual(original);
      if (phone) expect(await boardAt()).toBe(board);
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
      expect((await f.state()).comments.filter(c => c.body === 'Send once').map(c => c.images[0].client_release)).toEqual([before]);
      if (!phone) return;
      await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
      await expect(pane(page)).toHaveCount(0);
      expect(await boardAt()).toBe(board);
    } finally { await f.close(); }
  });
});

test('a failed version check retries, and an open Settings screen waits for the new version until it is closed', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const f = await started(page);
  try {
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const hosts = page.getByPlaceholder('auto (e.g. host-a, host-b)');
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
    await hosts.fill('desk');
    finish();
    await expect(notice).toBeVisible();
    await expect(hosts).toBeFocused();
    expect(await notice.evaluate(el => {
      const r = el.getBoundingClientRect();
      return el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
    })).toBe(true);
    let loads = 0;
    page.on('load', () => loads++);
    await hosts.blur();
    const response = page.waitForResponse(manifest);
    await wake();
    await response;
    await page.waitForTimeout(150);
    expect(loads).toBe(0);
    await expect(hosts).toHaveValue('desk');
    const saved = page.waitForResponse('**/api/commands');
    await page.getByRole('switch', { name: 'Automatic starts', exact: true }).click();
    expect((await saved).ok()).toBe(true);
    await page.waitForTimeout(400);
    expect(loads).toBe(0);
    await expect(hosts).toHaveValue('desk');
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

test('text written in Settings is whole after Close and reopen, also when the browser cannot store it', async ({ page }) => {
  await page.addInitScript(() => { const set = Storage.prototype.setItem; Storage.prototype.setItem = function(key, value) { if (key === 'overlord:settings') throw new Error('full'); set.call(this, key, value); }; });
  const f = await started(page);
  try {
    const gear = page.getByRole('button', { name: 'Settings', exact: true }), words = page.getByPlaceholder('overlord, agy, codex, tmux...'), text = `${'k'.repeat(2048)}z`;
    await gear.click();
    await expect(page.getByText('Kept on this device', { exact: true })).toBeVisible();
    await words.fill(text);
    await words.blur();
    await page.getByRole('button', { name: 'Close', exact: true }).click();
    await gear.click();
    await expect(words).toHaveValue(text);
    await expect(page.getByText('Not all kept: lasts until this page closes', { exact: true })).toBeVisible();
    await expect(page.getByText('Kept on this device', { exact: true })).toHaveCount(0);
  } finally { await f.close(); }
});

test('an open written edit defers reload and a conversation has no manual Done control', async ({ page }) => {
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
    // Opening a conversation records the current messages as seen without a manual Done button.
    await expect(pane(page).getByRole('button', { name: 'Done', exact: true })).toHaveCount(0);
    await expect(pane(page).getByRole('button', { name: 'Reopen', exact: true })).toHaveCount(0);
  } finally { await f.close(); }
});

test.describe('a covered phone conversation', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  for (const cover of ['Find', 'Settings']) test(`${cover} never exposes keys wired to a hidden Message`, async ({ page }, info) => {
    const f = new Fixture();
    try {
      await standalone(page, f, 'light');
      await page.locator('.decision .grounds').first().tap();
      // The open decision's answer is the conversation's one bottom input.
      const draft = pane(page).getByRole('textbox', { name: 'Your answer', exact: true });
      const keys = page.getByRole('group', { name: 'Virtual keyboard' });
      await draft.tap();
      for (const name of ['ㅎ', 'ㅏ']) await keys.getByRole('button', { name, exact: true }).tap();
      const settings = page.getByRole('dialog', { name: 'Settings' });
      const trigger = page.getByRole('button', { name: cover === 'Find' ? 'Boards and decisions' : 'Settings', exact: true });
      await trigger.tap();
      await expect(keys).toHaveCount(0);
      const field = cover === 'Find' ? page.getByRole('textbox', { name: 'Find a conversation' }) : settings.getByPlaceholder('auto (e.g. host-a, host-b)');
      await field.tap();
      await field.fill(cover === 'Find' ? 'Alpha' : 'More room');
      await expect(field).toBeFocused();
      await shot(page, info, 'covered-' + cover);
      await expect(keys).toHaveCount(0);
      await expect(draft).toHaveValue('하');
      await (cover === 'Find' ? trigger : settings.getByRole('button', { name: 'Close', exact: true })).tap();
      await expect(draft).toBeFocused();
      await keys.getByRole('button', { name: 'ㄴ', exact: true }).tap();
      await expect(draft).toHaveValue('하ㄴ');
      if (cover === 'Settings') {
        await trigger.tap();
        await expect(settings).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(draft).toBeFocused();
        await expect(draft).toHaveValue('하ㄴ');
      }
    } finally { await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });
});
