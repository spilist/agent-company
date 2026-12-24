import { expect, test, type Locator } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { kept, message, open, pane, shot, started } from './comment-fixture.ts';

test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
const title = 'Planning the next release and making the mobile conversation easier to read while typing';
const height = (element: Locator) => element.evaluate(e => e.getBoundingClientRect().height);
const select = (field: Locator, start: number, end: number) => field.evaluate((t: HTMLTextAreaElement, [a, b]) => {
  t.setSelectionRange(a, b);
  t.dispatchEvent(new Event('select', { bubbles: true }));
}, [start, end] as const);
const contact = (key: Locator, type: 'pointerdown' | 'pointerup' | 'pointercancel', pointerId = 7) =>
  key.dispatchEvent(type, { pointerId, pointerType: 'touch', bubbles: true, cancelable: true });

test('a tap targets Message, with the conversation and the growing field above the keys', async ({ page }, info) => {
  const f = await started(page, [title]);
  try {
    await open(page, title);
    const field = message(page);
    const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
    const key = (name: string) => keyboard.getByRole('button', { name, exact: true });
    await field.tap();
    await expect(field).toBeFocused();
    await expect(field).toHaveAttribute('inputmode', 'none');
    await expect(field).toHaveValue('');
    const original = await field.elementHandle();
    await field.evaluate(el => el.addEventListener('blur', () => el.setAttribute('data-blurred', 'yes')));
    await key('h').tap();
    await key('i').tap();
    await expect(field).toHaveValue('hi');
    await shot(page, info, 'phone-focused');
    expect(await height(pane(page).locator('h2').first())).toBeLessThan(30);
    expect(await height(pane(page).locator('.pane-body'))).toBeGreaterThan(300);
    const gap = () => keyboard.locator('.vkb-bottom').evaluate(el => innerHeight - el.getBoundingClientRect().bottom);
    expect(await gap()).toBeGreaterThanOrEqual(0);
    expect(await gap()).toBeLessThanOrEqual(10);
    await page.evaluate(() => document.documentElement.style.setProperty('--sb', '34px'));
    expect(await gap()).toBeGreaterThanOrEqual(34);
    expect(await gap()).toBeLessThanOrEqual(44);

    await select(field, 1, 1);
    await f.apply('fixture-codex', { operation: 'comment', thread: (await f.state()).comments[0].thread, body: 'A reply while typing.' });
    await expect(pane(page)).toContainText('A reply while typing.', { timeout: 15000 });
    await key('a').tap();
    await expect(field).toHaveValue('hai');
    await select(field, 3, 3);
    const small = await height(field);
    for (let i = 0; i < 8; i++) await key('Enter').tap();
    expect(await height(field)).toBeGreaterThan(small);
    expect(await height(field)).toBeLessThanOrEqual(168);
    await key('a').tap();
    await expect.poll(() => field.evaluate(el => el.scrollHeight - el.scrollTop - el.clientHeight)).toBeLessThanOrEqual(1);
    for (let i = 0; i < 9; i++) await key('Backspace').tap();
    expect(await height(field)).toBe(small);
    expect(await original!.evaluate(el => el === document.activeElement && !el.hasAttribute('data-blurred'))).toBe(true);
    await pane(page).getByRole('button', { name: 'Hide keyboard' }).tap();
    await page.setViewportSize({ width: 390, height: 544 });
    expect(await height(pane(page).locator('.pane-body'))).toBeGreaterThan(200);
    expect(await field.evaluate(el => el.getBoundingClientRect().bottom)).toBeLessThanOrEqual(544);
    await page.setViewportSize({ width: 390, height: 844 });
    const draft = 'A line that wraps when the viewport becomes narrower than before.\nA new line';
    await field.fill(draft);
    await page.reload();
    await expect(field).toHaveValue(draft);
    const wide = await height(field);
    expect(wide).toBeGreaterThan(small);
    await page.setViewportSize({ width: 280, height: 844 });
    await expect.poll(() => height(field)).toBeGreaterThan(wide);
  } finally { await f.close(); }
});

test('the first frame of each touch shows its letter and caret, including live Hangul', async ({ page, browserName }) => {
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    const field = message(page);
    await field.tap();
    const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
    const key = (name: string) => keyboard.getByRole('button', { name, exact: true });
    const samples = await field.evaluateHandle((t: HTMLTextAreaElement) => {
      const results: { type: string; ready: number; frame: number; text: string; selection: number[]; focused: boolean }[] = [];
      let start = 0, ready = -1, pressed = false;
      const replace = t.setRangeText.bind(t);
      t.setRangeText = (text: string, from?: number, to?: number, mode?: SelectionMode) => {
        if (from === undefined || to === undefined) replace(text);
        else replace(text, from, to, mode);
        if (pressed && ready < 0) ready = performance.now() - start;
      };
      document.addEventListener('pointerdown', e => {
        pressed = true;
        start = performance.now();
        ready = -1;
        requestAnimationFrame(() => results.push({
          type: e.pointerType, ready, frame: performance.now() - start, text: t.value,
          selection: [t.selectionStart, t.selectionEnd], focused: t === document.activeElement,
        }));
      }, true);
      document.addEventListener('pointerup', () => pressed = false, true);
      return results;
    });
    const names = ['ㅎ', 'ㅏ', 'ㄴ', 'ㄱ', 'ㅡ', 'ㄹ'];
    const expected = ['ㅎ', '하', '한', '한ㄱ', '한그', '한글'];
    const tap = async (name: string, committed: string) => {
      await key(name).tap();
      await expect(field).toHaveValue(committed);
      await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => resolve())));
    };
    for (const [index, name] of names.entries()) await tap(name, expected[index]!);
    await tap('Switch language · hold or swipe up for Emoji / Math', expected.at(-1)!);
    for (const name of 'keyboard') {
      const next = expected.at(-1) + name;
      expected.push(next);
      await tap(name, next);
    }
    await key('a').click({ delay: 90 });
    await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => resolve())));
    const data = await samples.jsonValue();
    data.splice(names.length, 1);
    console.log(browserName, 'pointerdown to range and first frame (ms)', data.map(({ ready, frame }) => [ready, frame]));
    expect(data.map(row => row.text)).toEqual([...expected, '한글keyboarda']);
    for (const [index, row] of data.entries()) {
      expect(row.type).toBe(index === expected.length ? 'mouse' : 'touch');
      expect(row.ready).toBeGreaterThanOrEqual(0);
      expect(row.selection).toEqual([row.text.length, row.text.length]);
      expect(row.focused).toBe(true);
    }
    await expect(field).toHaveValue('한글keyboarda');
    await field.press('b');
    await key('h').tap();
    await keyboard.getByRole('button', { name: /^Shift ·/ }).tap();
    await expect(field).toHaveValue('한글keyboardabh');
  } finally { await f.close(); }
});

test('pending contacts are reversible and only released text enters the stored draft and Write', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    const field = message(page);
    await field.tap();
    const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
    const key = (name: string) => keyboard.getByRole('button', { name, exact: true });
    const storage = 'ac.compose.thread.' + (await f.state()).comments[0].thread;
    const draft = () => page.evaluate(k => JSON.parse(localStorage.getItem(k) ?? '{}').body, storage);
    await field.fill('A selection B');
    await select(field, 1, 12);
    await contact(key('ㄱ'), 'pointerdown');
    await expect(field).toHaveValue('AㄱB');
    await contact(key('ㄱ'), 'pointercancel');
    await expect(field).toHaveValue('A selection B');
    expect(await field.evaluate((t: HTMLTextAreaElement) => [t.selectionStart, t.selectionEnd])).toEqual([1, 12]);
    await contact(key('ㄱ'), 'pointerdown');
    await contact(key('ㅏ'), 'pointerdown', 8);
    await contact(key('ㄱ'), 'pointerup');
    await contact(key('ㅏ'), 'pointerup', 8);
    await key('ㄱ').tap();
    await expect(field).toHaveValue('A각B');
    await contact(key('ㅏ'), 'pointerdown');
    await expect(field).toHaveValue('A가가B');
    await expect.poll(draft).toBe('A각B');
    await contact(key('ㅏ'), 'pointercancel');
    await expect(field).toHaveValue('A각B');
    await contact(key('ㅏ'), 'pointerdown');
    await pane(page).getByRole('button', { name: 'Write', exact: true }).tap();
    await contact(key('ㅏ'), 'pointerup');
    await expect(kept(page)).toContainText('A각B');
    await expect(field).toHaveValue('');
    expect((await f.state()).drafts!.map(d => d.command.body)).toEqual(['A각B']);
  } finally { await f.close(); }
});

test('a refused Write precedes Korean input typed meanwhile, including after a reload', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  try {
    const refusal = Promise.withResolvers<void>();
    await page.route('**/api/drafts/**', async route => {
      await refusal.promise;
      await route.fulfill({ status: 503, json: { error: 'The store is busy.' } });
    });
    await open(page, 'Alpha plan');
    const field = message(page);
    await field.tap();
    await field.fill('First');
    await pane(page).getByRole('button', { name: 'Write', exact: true }).tap();
    await expect(field).toHaveValue('');
    const key = (name: string) => page.getByRole('group', { name: 'Virtual keyboard' }).getByRole('button', { name, exact: true });
    await key('ㅎ').tap();
    await key('ㅏ').tap();
    await expect(field).toHaveValue('하');
    await expect(field).toBeFocused();
    refusal.resolve();
    await expect(field).toHaveValue('First\n하');
    await key('ㄴ').tap();
    await expect(field).toHaveValue('First\n한');
    await page.reload();
    await expect(field).toHaveValue('First\n한');
    expect((await f.state()).drafts).toEqual([]);
  } finally { await f.close(); }
});

test('an unreadable held draft stays intact when reopened without editing', async ({ page }) => {
  const f = await started(page);
  try {
    const storage = 'ac.compose.thread.' + (await f.state()).comments[0].thread;
    for (const [heldImages, images] of [[{}, []], [[], 'bad']]) {
      const raw = JSON.stringify({ keeping: { id: 'orphan', body: 'held', images: heldImages }, body: 'draft', images });
      await page.evaluate(({ storage, raw }) => localStorage.setItem(storage, raw), { storage, raw });
      for (let attempt = 0; attempt < 2; attempt++) {
        await open(page, 'Alpha plan');
        await expect(pane(page).getByRole('alert')).toContainText('The saved draft is unreadable');
        await expect(message(page)).toHaveValue('');
        await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
        expect(await page.evaluate(key => localStorage.getItem(key), storage)).toBe(raw);
      }
    }
  } finally { await f.close(); }
});

test('a typing burst shares one draft save and leaving the conversation flushes the next one', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    const field = message(page);
    await field.tap();
    const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
    const key = (name: string) => keyboard.getByRole('button', { name, exact: true });
    const writes = await page.evaluateHandle(storage => {
      const saved: string[] = [];
      const set = Storage.prototype.setItem;
      Storage.prototype.setItem = function(name, value) {
        if (name === storage) saved.push(JSON.parse(value).body);
        set.call(this, name, value);
      };
      return saved;
    }, 'ac.compose.thread.' + (await f.state()).comments[0].thread);
    await key('a').evaluate(async el => {
      for (let i = 0; i < 6; i++) {
        for (const type of ['pointerdown', 'pointerup']) el.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 4, pointerType: 'touch' }));
        await Promise.resolve();
      }
    });
    await expect(field).toHaveValue('aaaaaa');
    await expect.poll(() => writes.jsonValue()).toEqual(['aaaaaa']);
    // Refresh the conversation between edits. Even a page hide must not replay the first save.
    await f.apply('fixture-codex', { operation: 'comment', thread: (await f.state()).comments[0].thread, body: 'A reply during the pause.' });
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await expect(pane(page).getByText('A reply during the pause.', { exact: true })).toBeVisible();
    await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
    await key('Switch language · hold or swipe up for Emoji / Math').tap();
    await key('ㅎ').tap();
    await expect(field).toHaveValue('aaaaaaㅎ');
    await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
    expect(await writes.jsonValue()).toEqual(['aaaaaa', 'aaaaaaㅎ']);
    // A second tab saves a newer draft between this mount's read and its first effect.
    const storage = 'ac.compose.thread.' + (await f.state()).comments[0].thread;
    for (const interrupted of [false, true]) {
      if (interrupted) await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
      await page.evaluate(({ storage, interrupted }) => {
        if (interrupted) localStorage.setItem(storage, JSON.stringify({ keeping: { id: 'orphan', body: 'aaaaaaㅎ', images: [] }, body: '', images: [] }));
        const get = Storage.prototype.getItem;
        Storage.prototype.getItem = function(name) {
          const result = get.call(this, name);
          if (name === storage) {
            Storage.prototype.getItem = get;
            localStorage.setItem(name, JSON.stringify({ body: 'Another tab', images: [] }));
          }
          return result;
        };
      }, { storage, interrupted });
      await open(page, 'Alpha plan');
      await expect(field).toHaveValue('aaaaaaㅎ');
      await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
      await open(page, 'Alpha plan');
      await expect(field).toHaveValue('Another tab');
    }
    // The closed editor's Write is still in flight when the conversation is reopened; it settles after another tab saves, or alone.
    let response = Promise.withResolvers<boolean>();
    await page.route('**/api/drafts/**', async route => {
      if (await response.promise) await route.continue();
      else await route.fulfill({ status: 503, json: { error: 'The store is busy.' } });
    });
    const newer = JSON.stringify({ body: 'Newer tab', images: [] });
    for (const [text, replaced, accepted] of [['Another tab', true, true], ['Second write', false, true], ['Refused alone', false, false], ['Refused after', true, false]] as const) {
      response = Promise.withResolvers<boolean>();
      await field.fill(text);
      await pane(page).getByRole('button', { name: 'Write', exact: true }).tap();
      await expect(field).toHaveValue('');
      await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
      await open(page, 'Alpha plan');
      await expect(pane(page)).toContainText(text);
      if (replaced) await page.evaluate(([storage, newer]) => localStorage.setItem(storage, newer), [storage, newer]);
      response.resolve(accepted);
      await expect(pane(page).getByRole('group', { name: 'Message being written', exact: true })).toHaveCount(0);
      if (accepted) await expect(kept(page).filter({ hasText: text })).toHaveCount(1);
      else await expect(field).toHaveValue(text);
      const stored = replaced ? newer : accepted ? null : JSON.stringify({ body: text, images: [], failed: 'The written message was not kept; it is still in its input. The store is busy.' });
      await expect.poll(() => page.evaluate(storage => localStorage.getItem(storage), storage)).toBe(stored);
      await pane(page).getByRole('button', { name: 'Close conversation' }).tap();
      await open(page, 'Alpha plan');
      await expect(field).toHaveValue(replaced ? 'Newer tab' : accepted ? '' : text);
    }
    expect((await f.state()).drafts!.map(d => d.command.body)).toEqual(['Another tab', 'Second write']);
    expect(errors).toEqual([]);
  } finally { await f.close(); }
});

test('Backspace with another finger cannot commit or duplicate a pending letter', async ({ page }) => {
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    const field = message(page);
    await field.tap();
    const key = (name: string) => page.getByRole('group', { name: 'Virtual keyboard' }).getByRole('button', { name, exact: true });
    const storage = 'ac.compose.thread.' + (await f.state()).comments[0].thread;
    for (const action of ['pointercancel', 'pointerup'] as const) {
      await field.fill('ab');
      await contact(key('z'), 'pointerdown');
      await expect(field).toHaveValue('abz');
      await contact(key('Backspace'), 'pointerdown', 8);
      await contact(key('Backspace'), 'pointerup', 8);
      await contact(key('z'), action);
      const expected = action === 'pointercancel' ? 'a' : 'az';
      expect(await field.inputValue()).toBe(expected);
      expect(await field.evaluate((t: HTMLTextAreaElement) => t.selectionStart)).toBe(expected.length);
      await expect.poll(() => page.evaluate(k => JSON.parse(localStorage.getItem(k) ?? '{}').body, storage)).toBe(expected);
      await page.reload();
      await expect(field).toHaveValue(expected);
      if (action === 'pointercancel') await field.tap();
    }
  } finally { await f.close(); }
});

test('phone home sends through a stale poll and replays only the request whose receipt was lost', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await f.start();
    const views: string[] = [], posts: string[] = [];
    page.on('request', request => {
      if (request.url().endsWith('/api/state')) views.push(request.headers()['ac-view']!);
      if (request.url().endsWith('/api/commands')) posts.push(request.postData()!);
    });
    await page.goto(f.origin + '/agent-company/');
    await page.getByLabel('Access key', { exact: true }).fill(f.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).tap();
    const form = page.getByRole('form', { name: 'New request composer' });
    const input = form.getByRole('textbox'), send = form.getByRole('button', { name: 'Send', exact: true });
    await expect(form).toBeInViewport({ ratio: 1 });
    await expect(page.getByText('No decision is waiting for you.')).toBeInViewport();
    const photo = await page.screenshot({ path: info.outputPath('home.png') });
    await input.tap();
    await input.fill('One request');
    const posted = Promise.withResolvers<void>(), answer = Promise.withResolvers<void>();
    // Delay delivery to the application even if the browser already finished the fetch.
    await page.evaluate(async () => {
      const fetch = window.fetch, held = Promise.withResolvers<void>(), arrived = Promise.withResolvers<void>();
      window.addEventListener('release-poll', () => held.resolve(), { once: true });
      window.fetch = async (...args) => {
        const response = await fetch(...args);
        if (response.url.endsWith('/api/state')) {
          window.fetch = fetch;
          arrived.resolve();
          await held.promise;
        }
        return response;
      };
      window.dispatchEvent(new Event('online'));
      await arrived.promise;
    });
    await page.route('**/api/commands', async route => {
      const response = await route.fetch();
      posted.resolve();
      await answer.promise;
      await route.fulfill({ response });
    }, { times: 1 });
    await send.tap();
    await posted.promise;
    await input.tap();
    await input.fill('Next request');
    answer.resolve();
    await expect(page.getByText('Request received.', { exact: true })).toBeInViewport();
    await page.evaluate(() => window.dispatchEvent(new Event('release-poll')));
    await expect.poll(() => views.length).toBeGreaterThanOrEqual(3);
    await expect(input).toHaveValue('Next request');
    await expect(page).toHaveURL(f.origin + '/agent-company/');
    await page.screenshot({ path: info.outputPath('receipt.png') });
    expect(views.every(view => view === 'first')).toBe(true);

    // Lose the response after commit. Hold the detailed read so its reason is observable.
    const board = Promise.withResolvers<void>();
    await page.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] === 'board') await board.promise;
      await route.continue();
    });
    await page.route('**/api/commands', async route => {
      await route.fetch();
      await route.abort();
    }, { times: 1 });
    await form.locator('input[type=file]').setInputFiles({ name: 'home.png', mimeType: 'image/png', buffer: photo });
    await expect(form.getByLabel('Remove attached image')).toBeVisible();
    await send.tap();
    await expect(page.getByText(/Loading the full board to recover/)).toBeVisible();
    await expect.poll(() => views.at(-1)).toBe('board');
    board.resolve();
    await expect(page.getByRole('region', { name: 'Everything else whiteboard' })).toBeVisible();
    const retry = page.getByRole('button', { name: 'Retry saved submission' });
    await retry.tap();
    await input.fill('After recovery');
    await send.tap();
    await expect.poll(async () => (await f.state()).comments.map(c => c.body)).toEqual(['One request', 'Next request', 'After recovery']);
    expect(posts).toHaveLength(4);
    expect(posts[2]).toBe(posts[1]);
    expect((await f.state()).comments[1]!.images).toHaveLength(1);
    await page.setViewportSize({ width: 1280, height: 800 });
    await expect(form).toBeInViewport();
    await page.screenshot({ path: info.outputPath('desktop.png') });
  } finally { await f.close(); }
});

test('dictation gives the same focused field to the phone keyboard, and a swipe on Space opens nothing', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page), field = message(page), kbd = page.getByRole('group', { name: 'Virtual keyboard' });
  try {
    await open(page, 'Alpha plan');
    await field.tap();
    const space = (await kbd.getByRole('button', { name: 'Space', exact: true }).boundingBox())!, x = space.x + space.width / 2;
    await page.mouse.move(x, space.y + 10); await page.mouse.down();
    await page.mouse.move(x, space.y - 40, { steps: 4 });
    await expect(page.locator('.vkb-arc-overlay')).toHaveCount(0);
    await page.mouse.up();
    await kbd.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    await field.evaluate(el => el.addEventListener('blur', () => { el.dataset.blurred = ''; }));
    await pane(page).getByRole('button', { name: 'Dictate', exact: true }).tap();
    await expect(kbd).toHaveCount(0);
    await expect(field).toBeFocused();
    await expect(field).toHaveAttribute('inputmode', 'text');
    await expect(field, 'WebKit drops a mode change that follows a blur').not.toHaveAttribute('data-blurred');
    await expect(field).toHaveValue('ㅎ');
  } finally { await f.close(); }
});

for (const [width, height] of [[1440, 900], [390, 844]] as const) test(`every place writes in the same bottom row, and a goal keeps and sends its own words during a slow save at ${width}px`, async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width, height }, hasTouch: width < 500, isMobile: width < 500 });
  const page = await context.newPage(), f = new Fixture(), { promise: saved, resolve: save } = Promise.withResolvers<void>();
  await f.start();
  const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Make first use work.', session: 'fixture-codex' })).result.thread as string;
  await f.enroll();
  const source = (await f.state()).comments[0]!.source, made: string[] = [];
  for (const name of ['Alpha', 'Beta']) {
    const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: `${name} works`, intent: 'Own failures.', source, reason: 'Interpret the request' })).result.object as string;
    await f.apply('commander', { operation: 'place_goal', mission, area: 'board', previous: null, reason: 'Short label.', mission_revision: 1, display_title: `${name} works` });
    made.push(mission);
  }
  const row = (label: string) => page.getByRole('form', { name: `${label} composer`, exact: true }).evaluate(form => {
    const rects = [...form.querySelectorAll('textarea, .row button')].map(el => el.getBoundingClientRect()).filter(r => r.width);
    return { height: form.clientHeight, below: innerHeight - form.getBoundingClientRect().bottom, tops: new Set(rects.map(r => r.top)).size, controls: rects.length };
  });
  const visit = async (name: string) => {
    if (width < 500) await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link', { name: `${name} works` }).click();
  };
  try {
    await f.openAuthenticated(page);
    await expect(page.getByLabel('New request', { exact: true })).toBeVisible();
    const home = await row('New request');
    expect(home).toEqual({ height: 60, below: 0, tops: 1, controls: width < 500 ? 5 : 4 });
    const note = page.getByRole('textbox', { name: 'New post-it', exact: true }), goal = (name: string) => page.getByRole('heading', { level: 1, name: `${name} works`, exact: true });
    await page.route('**/api/drafts/**', async route => { await saved; await route.continue(); });
    await page.getByLabel('New request', { exact: true }).fill('Asked at home'); await page.getByRole('button', { name: 'Write', exact: true }).click();
    await visit('Alpha'); await expect(goal('Alpha')).toBeVisible();
    expect(await row('New post-it')).toEqual(home);
    await note.fill('Words for Alpha');
    await visit('Beta'); await expect(goal('Beta')).toBeVisible();
    await expect(note).toHaveValue('');
    await note.fill('Words for Beta');
    await page.goBack(); await expect(goal('Alpha')).toBeVisible();
    await expect(note).toHaveValue('Words for Alpha');
    await page.getByRole('form', { name: 'New post-it composer', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    await expect(note, 'a save elsewhere holds nothing back here').toHaveValue('');
    await note.fill('Private follow-up'); save();
    await expect.poll(async () => (await f.state()).comments.map(c => c.body).sort()).toEqual(['Asked at home', 'Make first use work.', 'Words for Alpha']);
    await expect(note).toHaveValue('Private follow-up');
    await open(page, 'Words for Alpha');
    await expect(message(page)).toBeVisible(); expect(await row('Message')).toEqual(home);
    const state = await f.state(), sent = state.comments.find(c => c.body === 'Words for Alpha')!;
    expect(state.threads.find(t => t.id === sent.thread)!.target).toEqual({ kind: 'mission', id: made[0] });
  } finally { save(); await context.close(); await f.close(); }
});

test('the board ends where the input starts while the phone keyboard is open', async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(window, 'visualViewport', { value: Object.assign(new EventTarget(), { height: innerHeight, offsetTop: 0, scale: 1 }) }));
  const f = await started(page);
  try {
    await (await f.fresh(page)).getByRole('button', { name: 'Dictate', exact: true }).tap();
    await page.evaluate(() => { Object.assign(window.visualViewport!, { height: 500 }); window.visualViewport!.dispatchEvent(new Event('resize')); });
    await expect(page.locator('body')).toHaveClass(/(^| )kb( |$)/);
    const stage = (await page.locator('.stage').boundingBox())!, form = (await page.getByRole('form', { name: 'New post-it composer', exact: true }).boundingBox())!;
    expect([stage.y + stage.height, form.y + form.height]).toEqual([form.y, 500]);
  } finally { await f.close(); }
});
