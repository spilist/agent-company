import { test, expect, type Page } from '@playwright/test';
import { Fixture, pauseClock, recordState } from './workspace-fixture.ts';
import { message, open, pane, started, toAnswer, toMessage, turned, stood } from './comment-fixture.ts';

test.describe('decision replacement', () => {
  test('one decision survives replacement and old links explain closure', async ({ browser }, info) => {
    const f = new Fixture();
    const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const page = await context.newPage();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Plan today', session: 'fixture-codex' })).result.thread;
      await f.enroll();
      await f.connect(page);
      const ask = async (body: string, grounds?: string, supersedes: string | null = null) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, grounds, options: ['Keep it'], respondent: 'commander', affects: [], supersedes })).key;
      const cards = page.locator('[data-decision]');
      const original = await ask('Which goals should we keep?', 'Retain the original calendar.');
      await expect(cards).toHaveCount(1);
      const href = await cards.locator('a.grounds').getAttribute('href');
      const next = await ask('Keep the daily schedule?', undefined, original);
      await expect(cards).toContainText('replaces an earlier one');
      await expect(cards).toHaveCount(1);
      await page.screenshot({ path: info.outputPath('replacement.png') });
      await cards.getByRole('link', { name: 'Open decision' }).click();
      await (await stood(page.locator('[data-decision-target]').getByRole('button', { name: 'Keep it', exact: true }))).click();
      await expect(cards).toHaveCount(0);
      await page.goto(new URL(href!, page.url()).href);
      const old = page.locator(`[data-decision-target="${original}"]`);
      await expect(old).toContainText('main replaced this decision');
      await expect(page.locator(`[data-decision-target="${next}"] [data-state="answered"]`)).toBeVisible();
      await expect(old.getByText('Retain the original calendar.', { exact: true })).toBeVisible();
      await page.screenshot({ path: info.outputPath('answered.png') });
      const recognized = await ask('Keep this milestone?');
      await page.goto(new URL(href!.replace(original, recognized), page.url()).href);
      const words = 'Leave that milestone in place.';
      const bottom = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
      await bottom.getByLabel('Your answer', { exact: true }).fill(words);
      await bottom.getByRole('button', { name: 'Comment', exact: true }).click();
      await expect(bottom.getByLabel('Your answer', { exact: true })).toHaveValue('');
      const read = await f.state();
      expect(read.questions.find(q => q.id === recognized)!.answer).toBeNull();
      const comment = read.comments.find(c => c.body === words)!.id;
      const digest = (await f.state()).comments.find(c => c.id === comment)!.source.snapshot;
      await f.apply('fixture-codex', { operation: 'recognize_answer', thread, question: recognized, basis: (await f.thread(thread)).basis, comment, digest, choice: 'Keep it', rationale: 'The commander asked to retain this milestone.' });
      await page.goto(new URL(href!.replace(original, recognized), page.url()).href);
      await expect(page.locator(`[data-decision-target="${recognized}"]`)).toContainText("main recorded the commander's comment as Keep it.");
      await expect(page.locator(`[data-decision-target="${recognized}"]`)).toContainText('The commander asked to retain this milestone.');
      const question = await ask('Which tools should run?', 'Review both launch schedules.');
      const reason = 'Both tools can start automatically, as you clarified in the conversation.';
      await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question, reason });
      await page.goto(new URL(href!.replace(original, question), page.url()).href);
      const closed = page.locator(`[data-decision-target="${question}"]`);
      await expect(closed).toContainText('Withdrawn by main');
      await expect(closed).toContainText(reason);
      await expect(closed).toBeInViewport();
      await expect(closed.getByText('Review both launch schedules.', { exact: true })).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
      await page.screenshot({ path: info.outputPath('withdrawn.png') });
      await page.goto(`${f.origin}/agent-company/`);
      await f.whole(page);
      await expect(page.getByText('No decision is waiting for you.')).toBeVisible();
      await expect(page.locator(`[data-thread="${thread}"]`).first()).toContainText(`Withdrawn · ${reason}`);
    } finally {
      await context.close();
      await f.close();
    }
  });
});

for (const width of [390, 1280]) {
  test(`read closed decisions by respondent on demand at ${width}px`, async ({ browser }, info) => {
    const f = new Fixture();
    const context = await browser.newContext({ viewport: { width, height: width === 390 ? 844 : 800 }, hasTouch: width === 390, isMobile: width === 390 });
    const page = await context.newPage();
    const delay = Promise.withResolvers<void>();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Planning', session: 'fixture-codex' })).result.thread;
      await f.enroll();
      const ask = async (body: string, respondent = 'commander', supersedes: string | null = null) => f.apply('fixture-codex', {
        operation: 'question', thread, basis: (await f.thread(thread)).basis, body, respondent, options: ['Keep'], grounds: 'A record for next year.', affects: [], supersedes,
      });
      const own = await ask('Archive the report?', 'fixture-codex');
      await f.apply('fixture-codex', { operation: 'answer', thread, question: own.key, basis: own.result.response_basis, body: 'Keep the original' });
      const human = await ask('Keep the date?', 'commander', own.key);
      const words = 'Leave the date alone.';
      await f.apply('commander', { operation: 'comment', thread, body: words });
      const comment = (await f.state()).comments.find(c => c.body === words)!;
      const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Records', session: 'fixture-codex' })).result.thread;
      const unknown = await f.apply('fixture-codex', { operation: 'question', thread: other, basis: (await f.thread(other)).basis, body: 'Legacy decision?', respondent: 'fixture-codex', options: ['Keep'], affects: [], supersedes: null });
      await f.apply('fixture-codex', { operation: 'answer', thread: other, question: unknown.key, basis: unknown.result.response_basis, body: 'No role recorded' });
      const recognized = await f.apply('fixture-codex', { operation: 'recognize_answer', thread, question: human.key, basis: (await f.thread(thread)).basis, comment: comment.id, digest: comment.source.snapshot, choice: 'Keep', rationale: 'The date was confirmed.' });
      const originalSchedule = await ask('Original schedule?', 'commander', human.key);
      const replacement = await ask('New schedule?', 'commander', originalSchedule.key);
      await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question: replacement.key, reason: 'Scheduled already.' });
      if (width !== 390) await ask('Still pending?');

      // Count only reads caused by connecting and opening History.
      await pauseClock(page);
      let projected = true;
      const reads = await recordState(page);
      await page.route('**/api/state', async route => {
        if (route.request().headers()['ac-view'] !== 'board') return route.continue();
        await delay.promise;
        const response = await route.fetch({ headers: { ...route.request().headers(), 'ac-base': '' } });
        if (response.status() !== 200) return route.fulfill({ response });
        const board = await response.json();
        // Keep the actual server marker on the first answer and model an older record without one.
        for (const c of board.comments) {
          if (!projected || c.body === 'No role recorded') delete c.main_at_write;
        }
        return route.fulfill({ response, json: board });
      });
      const pending = page.locator('[data-decision]');
      const toggle = page.getByRole('button', { name: 'History', exact: true });
      if (width === 390) {
        await page.goto(`${f.origin}/agent-company/`);
        await page.getByLabel('Access key', { exact: true }).fill(f.token);
        await page.getByRole('button', { name: 'Connect', exact: true }).tap();
        await expect(page.getByText('No decision is waiting for you.')).toBeInViewport();
        await expect(toggle).toBeInViewport();
        expect(reads.map(read => read.view)).toEqual(['first']);
        await page.screenshot({ path: info.outputPath('first-empty.png') });
        await toggle.tap();
        await expect(page.getByText('Loading the full board…')).toBeVisible();
        delay.resolve();
      } else {
        delay.resolve();
        await f.connect(page);
        await expect(pending).toHaveCount(1);
        await toggle.click();
      }
      const history = page.getByRole('region', { name: 'Decision history' });
      const entries = history.locator('details'), filter = history.getByLabel('Decided by');
      await expect(entries).toHaveCount(1);
      await filter.selectOption('All');
      await expect(entries).toHaveCount(5);
      await expect(entries.first()).toBeInViewport();
      expect(reads.map(read => read.view)).toEqual(width === 390 ? ['first', 'board'] : ['board']);
      await page.screenshot({ path: info.outputPath(`opened-${width}.png`) });
      await expect(entries.first()).toContainText('Withdrawn by main');
      await entries.first().locator('summary').click();
      await expect(history.getByText('Scheduled already.')).toBeVisible();
      await expect(entries.nth(1)).toContainText('Replaced by main');
      // The source comment precedes the other thread's answer, but recognition closes the decision later.
      await expect(entries.nth(2)).toContainText('Keep the date?');
      await expect(entries.nth(2).locator('time')).toHaveAttribute('datetime', recognized.result.recognition.recorded_at);
      await expect(entries.nth(3)).toContainText('Legacy decision?');
      await filter.selectOption('Commander');
      await expect(entries).toHaveCount(1);
      await entries.locator('summary').click();
      await expect(entries).toContainText('Answered by Commander');
      await expect(entries).toContainText(words);
      await expect(entries).toContainText('Keep · recorded by main');
      await expect(entries).toContainText('The date was confirmed.');
      await filter.selectOption('Main');
      await expect(entries).toHaveCount(1);
      await entries.locator('summary').click();
      await expect(entries).toContainText('Answered by main');
      await expect(entries).toContainText('Keep the original');
      await expect(entries).toContainText('A record for next year.');
      await expect(entries.locator('time')).toHaveAttribute('datetime', (await f.state()).comments.find(c => c.body === 'Keep the original')!.recorded_at);
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
      await page.screenshot({ path: info.outputPath(`history-${width}.png`) });
      const link = entries.getByRole('link');
      if (width === 390) await link.tap(); else await link.click();
      const closed = page.locator(`[data-decision-target="${own.key}"]`);
      await expect(closed).toBeInViewport();
      await expect(closed.locator('.grounds')).toBeVisible();
      await expect(closed.locator('[data-state="answered"]')).toBeVisible();
      await page.screenshot({ path: info.outputPath(`source-${width}.png`) });
      await expect(pending).toHaveCount(width === 390 ? 0 : 1);
      if (width !== 390) await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question: (await f.state()).questions.find(q => q.current)!.id, reason: 'Resolved elsewhere.' });
      projected = false;
      await page.goto(`${f.origin}/agent-company/`);
      await expect(pending).toHaveCount(0);
      await toggle.click();
      await filter.selectOption('All');
      await expect(entries).toHaveCount(width === 390 ? 5 : 6);
      await expect(filter.getByRole('option')).toHaveText(['All', 'Commander']);
      await expect(filter.getByRole('option', { name: 'Main', exact: true })).toHaveCount(0);
      await expect(entries.filter({ hasText: 'Keep the original' })).toHaveCount(1);
    } finally {
      delay.resolve();
      await f.closeRouted(page);
      await context.close();
    }
  });
}

test('a History tap survives an unavailable board and refuses a partial response', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 844 });
    // The page's own three-second poll would take one of the counted answers; only the taps may read.
    await pauseClock(page);
    let stage = 0, attempt = 0;
    await page.route('**/api/state', async route => {
      const headers = route.request().headers();
      if (headers['ac-view'] !== 'board') return route.continue();
      if (!stage) return route.fulfill({ status: 503, json: {} });
      if (++attempt === 1) return route.continue({ headers: { ...headers, 'ac-view': 'first' } });
      return route.continue();
    });
    await page.goto(`${f.origin}/agent-company/`);
    await page.getByLabel('Access key', { exact: true }).fill(f.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await page.getByRole('button', { name: 'History', exact: true }).click();
    const history = page.getByRole('region', { name: 'Decision history' });
    await expect(page.locator('.first-read')).toContainText('Loading the full board…');
    await page.clock.runFor(12_000);
    for (const message of ['Workspace unavailable (503)', 'Expected the full board.']) {
      await expect(page.locator('.first-read')).toContainText(message);
      await expect(history).toHaveCount(0);
      stage++;
      await page.getByRole('button', { name: 'Reconnect', exact: true }).click();
    }
    await expect(history).toBeInViewport();
    await expect(history).toContainText('No past decisions in this view.');
    expect(attempt).toBe(2);
  } finally { await f.close(); }
});

const png = { name: 'observation.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') };
const answer = (page: Page) => pane(page).getByLabel('Your answer', { exact: true });
const control = (page: Page, name: string) => pane(page).getByRole('button', { name, exact: true });

async function asked(page: Page) {
  const f = await started(page, ['Alpha plan']);
  const thread = (await f.state()).comments[0].thread;
  await f.enroll();
  const ask = async (body = 'Ship it now?', supersedes: string | null = null) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options: ['Later'], respondent: 'commander', affects: [], supersedes }) as { key: string }).key;
  const question = await ask();
  const said = async () => (await f.state()).comments.filter(c => c.thread === thread && c.actor === 'commander').map(c => c.body);
  return { f, ask, thread, question, said };
}

for (const [width, height, touch] of [[390, 844, true], [1280, 800, false]] as const) test.describe(`what an input keeps at ${width}px`, () => {
  test.use({ viewport: { width, height }, hasTouch: touch, isMobile: touch });

  if (touch) for (const how of ['Comment', 'Note only']) for (const reopened of ['after', 'before']) test(`a ${how} confirmed ${reopened} its conversation opens again is not called unsent`, async ({ page }) => {
    const { f, said } = await asked(page);
    let arrive = () => {};
    try {
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answer(page).fill('Check the price first');
      const held = new Promise<void>(done => { arrive = done; });
      await page.route('**/api/commands', async route => { const response = await route.fetch(); await held; await route.fulfill({ response }); }, { times: 1 });
      await control(page, how).click();
      await expect.poll(said).toHaveLength(2);
      await control(page, 'Close conversation').click();
      await expect(pane(page)).toHaveCount(0);
      // The next read of the workspace takes the confirmed mark away, sometimes before anyone looks.
      const settle = async () => { arrive(); await expect.poll(() => page.evaluate(() => { const mark = localStorage.getItem('ac.pending.actor.commander'); return !mark || JSON.parse(mark).committed; })).toBe(true); };
      if (reopened === 'after') await settle();
      await open(page, 'Alpha plan');
      if (reopened === 'before') { await expect(control(page, 'Answer the decision · not sent yet').or(answer(page))).toBeVisible(); await settle(); }
      if (!await answer(page).count()) { await expect(control(page, 'Answer the decision')).toBeVisible(); await toAnswer(page); }
      await expect(answer(page)).toHaveValue('');
      await page.reload();
      await expect(pane(page)).toBeVisible();
      await expect(pane(page).getByRole('button', { name: /not sent yet/ })).toHaveCount(0);
      expect(await said()).toEqual(['Alpha plan', 'Check the price first']);
    } finally { arrive(); await f.closeRouted(page); }
  });

  if (touch) for (const later of ['', 'Check the price first, then the date']) test(`a comment retried from the board leaves its input${later ? ' unless its words changed' : ''}`, async ({ page }) => {
    const { f, said } = await asked(page);
    try {
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answer(page).fill('Check the price first');
      await page.route('**/api/commands', async route => { await route.fetch(); await route.abort('connectionreset'); }, { times: 1 });
      await control(page, 'Comment').click();
      const retry = page.getByRole('button', { name: 'Retry saved submission', exact: true });
      await expect(retry).toBeVisible();
      if (later) await answer(page).fill(later);
      await control(page, 'Close conversation').click();
      await retry.click();
      await expect(retry).toHaveCount(0);
      await open(page, 'Alpha plan');
      await expect(answer(page)).toHaveValue(later);
      expect(await said()).toEqual(['Alpha plan', 'Check the price first']);
    } finally { await f.closeRouted(page); }
  });

  if (touch) test('words wait for their image before they go to the question that replaced theirs', async ({ page }) => {
    const { f, ask, question } = await asked(page);
    let arrive = () => {};
    try {
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answer(page).fill('See the picture');
      const held = new Promise<void>(done => { arrive = done; });
      await page.route('**/api/images', async route => { await held; await route.continue(); });
      await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(png);
      await expect(pane(page).getByText('Uploading image 1 of 1…')).toBeVisible();
      await ask('Ship it tomorrow?', question);
      const go = control(page, 'Answer the new question');
      await expect(go).toBeVisible();
      await expect(control(page, 'Switch to message')).not.toHaveAttribute('aria-disabled', 'true');
      await expect(go).toBeDisabled();
      arrive();
      await go.click();
      await expect(pane(page).locator('.target')).toContainText('Ship it tomorrow?');
      await expect(answer(page)).toHaveValue('See the picture');
      await expect(pane(page).locator('.thumb img')).toHaveCount(1);
    } finally { arrive(); await f.closeRouted(page); }
  });

  if (touch) test('words this browser cannot save for the new question stay where they are', async ({ page }) => {
    const { f, ask, question } = await asked(page);
    try {
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answer(page).fill('Long and careful');
      await expect.poll(() => page.evaluate(id => localStorage.getItem(`ac.answer.${id}`), question)).toBe('Long and careful');
      await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(png);
      await expect(pane(page).locator('.thumb img')).toHaveCount(1);
      await ask('Ship it tomorrow?', question);
      const go = control(page, 'Answer the new question');
      await expect(go).toBeEnabled();
      await page.evaluate(() => {
        const real = Storage.prototype.setItem;
        Object.assign(window, { heal: () => { Storage.prototype.setItem = real; } });
        Storage.prototype.setItem = function (key, value) { if (key.startsWith('ac.answer.images.')) throw new DOMException('Full', 'QuotaExceededError'); real.call(this, key, value); };
      });
      await go.click();
      await expect(pane(page).getByText('This browser could not keep your words for the other input. They are still here.')).toBeVisible();
      await expect(answer(page)).toHaveValue('Long and careful');
      expect(await page.evaluate(id => localStorage.getItem(`ac.answer.${id}`), question)).toBe('Long and careful');
      await page.evaluate(() => (window as unknown as { heal: () => void }).heal());
      await go.click();
      await expect(pane(page).locator('.target')).toContainText('Ship it tomorrow?');
      await expect(answer(page)).toHaveValue('Long and careful');
    } finally { await f.close(); }
  });

  if (touch) test('a saved answer this browser cannot read leaves the conversation open to write in', async ({ page }) => {
    const { f, question, said } = await asked(page);
    try {
      await page.evaluate(id => localStorage.setItem(`ac.answer.images.commander.${id}`, '{'), question);
      await page.reload();
      await open(page, 'Alpha plan');
      await expect(control(page, 'Answer the decision · needs a look')).toBeVisible();
      await toAnswer(page);
      await expect(pane(page).getByText('The saved draft is unreadable.')).toBeVisible();
      await toMessage(page);
      await message(page).fill('Still able to write');
      await pane(page).locator('button.send').click();
      await expect.poll(said).toEqual(['Alpha plan', 'Still able to write']);
    } finally { await f.close(); }
  });

  test('the send keys send nothing in the moment after the input turns', async ({ page }) => {
    const { f, said } = await asked(page);
    try {
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answer(page).fill('Half an answer');
      await toMessage(page);
      await expect(control(page, 'Answer the decision · not sent yet')).not.toHaveAttribute('aria-disabled', 'true');
      const met = await pane(page).evaluate(async el => {
        el.querySelector<HTMLElement>('.offered .aim')!.click();
        while (!el.querySelector('[data-decision-composer]')) await new Promise(requestAnimationFrame);
        const input = el.querySelector<HTMLTextAreaElement>(':scope > .composer textarea')!, off = el.querySelector<HTMLButtonElement>(':scope > .composer .send')!.disabled;
        input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
        return { off, words: input.value };
      });
      expect(met).toEqual({ off: true, words: 'Half an answer' });
      await expect(control(page, 'Comment')).toBeEnabled();
      await expect(answer(page)).toHaveValue('Half an answer');
      expect(await said()).toEqual(['Alpha plan']);
      await answer(page).press('Control+Shift+Enter');
      await expect.poll(said).toEqual(['Alpha plan', 'Half an answer']);
      await toMessage(page);
      await turned(page);
      await pane(page).evaluate(async el => {
        el.querySelector<HTMLElement>('.offered .aim')!.click();
        while (!el.querySelector('[data-decision-composer]')) await new Promise(requestAnimationFrame);
        const input = el.querySelector<HTMLTextAreaElement>(':scope > .composer textarea')!;
        input.value = 'Typed at once';
        input.dispatchEvent(new InputEvent('input', { bubbles: true }));
        input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
      });
      await expect.poll(said).toEqual(['Alpha plan', 'Half an answer', 'Typed at once']);
    } finally { await f.close(); }
  });

  for (const act of ['a touch', 'Write']) test(`an older draft that returns after an answer waits for ${act} before it can be sent`, async ({ page }) => {
    const { f, said } = await asked(page);
    const at = (x: number, y: number) => touch ? page.touchscreen.tap(x, y) : page.mouse.click(x, y);
    try {
      await open(page, 'Alpha plan');
      await message(page).fill('Old and unfinished');
      await toAnswer(page);
      await answer(page).fill('Yes');
      const place = (await control(page, 'Send answer ↗').boundingBox())!, x = place.x + place.width / 2, y = place.y + place.height / 2;
      await at(x, y);
      await expect(message(page)).toHaveValue('Old and unfinished');
      await expect(pane(page).getByText('Messages still waiting were not sent.')).toBeVisible();
      await page.waitForTimeout(1500);
      await at(x, y);
      await expect(pane(page).locator('button.send')).toBeDisabled();
      await page.waitForTimeout(1000);
      expect(await said()).toEqual(['Alpha plan', 'Yes']);
      if (act === 'Write') await control(page, 'Write').click(); else await message(page).click();
      await expect(pane(page).getByText('Messages still waiting were not sent.')).toHaveCount(0);
      await pane(page).locator('button.send').click();
      await expect.poll(said).toEqual(['Alpha plan', 'Yes', 'Old and unfinished']);
    } finally { await f.close(); }
  });

  if (touch) test('an answer that leaves nothing waiting holds nothing back later', async ({ page }) => {
    const { f, said } = await asked(page);
    try {
      const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Beta plan', session: 'fixture-codex' })).result.thread as string;
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answer(page).fill('Yes');
      await control(page, 'Send answer ↗').click();
      await expect(message(page)).toHaveValue('');
      await turned(page);
      await f.keep('commander', '0f8fad5b-d9cb-469f-a165-70867728950e', 0, { operation: 'comment', thread: other, body: 'Written elsewhere' });
      await expect(pane(page).locator('button.send')).toBeEnabled();
      await expect(pane(page).getByText('Messages still waiting were not sent.')).toHaveCount(0);
      expect(await said()).toEqual(['Alpha plan', 'Yes']);
    } finally { await f.close(); }
  });
});

const unkept = (page: Page) => pane(page).locator('[data-notice="composer-unkept"]');
const refused = { name: 'x.png', mimeType: 'image/png', buffer: Buffer.from('not an image') };

async function heldSave(page: Page, times?: number) {
  const gate = Promise.withResolvers<boolean>(), arrived = Promise.withResolvers<void>();
  await page.route('**/api/drafts/**', async route => {
    if (route.request().method() !== 'PUT') return route.fallback();
    arrived.resolve();
    if (await gate.promise) await route.continue(); else await route.abort('failed');
  }, { times });
  return { arrived: arrived.promise, let: (through: boolean) => gate.resolve(through) };
}

test.describe('words not confirmed as recorded', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test('a Send that fails after the input turned is called unsent and comes back with its reason', async ({ page }) => {
    const { f, said } = await asked(page);
    let save: Awaited<ReturnType<typeof heldSave>> | undefined;
    try {
      await open(page, 'Alpha plan');
      await turned(page);
      save = await heldSave(page, 1);
      await message(page).fill('Stop the rollout now');
      await pane(page).locator('button.send').tap();
      await save.arrived;
      await toAnswer(page);
      await expect(control(page, 'Switch to message · not sent yet')).toBeVisible();
      save.let(false);
      await expect.poll(() => page.evaluate(() => Object.entries(localStorage).some(([key, text]) => key.startsWith('ac.compose.thread.') && JSON.parse(text).body === 'Stop the rollout now'))).toBe(true);
      await expect(control(page, 'Switch to message · not sent yet')).toBeVisible();
      await page.reload();
      await expect(control(page, 'Switch to message · not sent yet')).toBeVisible();
      await toMessage(page);
      await expect(message(page)).toHaveValue('Stop the rollout now');
      await expect(unkept(page)).toContainText('The written message was not kept; it is still in its input.');
      expect(await said()).toEqual(['Alpha plan']);
      await turned(page);
      await pane(page).locator('button.send').tap();
      await expect.poll(said).toEqual(['Alpha plan', 'Stop the rollout now']);
      await expect(unkept(page)).toHaveCount(0);
    } finally { save?.let(false); await f.closeRouted(page); }
  });

  test('no choice is sent past words whose save is on its way or failed', async ({ page }) => {
    const { f, said } = await asked(page);
    let save: Awaited<ReturnType<typeof heldSave>> | undefined;
    try {
      await open(page, 'Alpha plan');
      await toAnswer(page);
      save = await heldSave(page, 1);
      await answer(page).fill('Only after the backup');
      await answer(page).press('Control+Enter');
      await save.arrived;
      await (await stood(control(page, 'Later'))).tap();
      await expect(pane(page).locator('[data-notice="question-problem"]')).toContainText('still being saved');
      await toMessage(page);
      await expect(control(page, 'Answer the decision · not sent yet')).toBeVisible();
      save.let(false);
      await expect.poll(() => page.evaluate(() => Object.entries(localStorage).some(([key, text]) => key.startsWith('ac.answer.') && text === 'Only after the backup'))).toBe(true);
      await (await stood(control(page, 'Later'))).tap();
      await expect(answer(page)).toHaveValue('Only after the backup');
      await expect(unkept(page)).toContainText('was not kept');
      expect(await said()).toEqual(['Alpha plan']);
      await (await stood(control(page, 'Later'))).tap();
      await expect.poll(said).toEqual(['Alpha plan', 'Later\n\nOnly after the backup']);
    } finally { save?.let(false); await f.closeRouted(page); }
  });

  test('words whose save failed stay in reach when their decision is withdrawn, also after a reload', async ({ page }) => {
    const { f, thread, question } = await asked(page);
    let save: Awaited<ReturnType<typeof heldSave>> | undefined;
    try {
      await open(page, 'Alpha plan');
      await toAnswer(page);
      save = await heldSave(page, 1);
      await answer(page).fill('Only after the backup');
      await answer(page).press('Control+Enter');
      await save.arrived;
      await toMessage(page);
      save.let(false);
      await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question, reason: 'Not needed' });
      const left = control(page, 'Words for a closed decision · not sent yet');
      await expect(left).toBeVisible({ timeout: 15000 });
      await page.reload();
      await expect(left).toBeVisible();
      await turned(page);
      await left.tap();
      await expect(pane(page).locator(':scope > .composer textarea.text')).toHaveValue('Only after the backup');
      await turned(page);
      await control(page, 'Send as a message').tap();
      await expect.poll(async () => (await f.state()).comments.some(c => c.body === 'Only after the backup')).toBe(true);
    } finally { save?.let(false); await f.closeRouted(page); }
  });

  test('a save that succeeds after the input turned away and back leaves nothing called unsent', async ({ page }) => {
    const { f, said } = await asked(page);
    let save: Awaited<ReturnType<typeof heldSave>> | undefined;
    try {
      await open(page, 'Alpha plan');
      await toAnswer(page);
      save = await heldSave(page, 1);
      await answer(page).fill('Only after the backup');
      await answer(page).press('Control+Enter');
      await save.arrived;
      await toMessage(page);
      await toAnswer(page);
      await toMessage(page);
      save.let(true);
      await expect(pane(page).getByRole('group', { name: 'Written message', exact: true })).toContainText('Only after the backup');
      await expect(control(page, 'Answer the decision')).toBeVisible();
      await toAnswer(page);
      await expect(answer(page)).toHaveValue('');
      await toMessage(page);
      await turned(page);
      await pane(page).locator('button.send').tap();
      await expect.poll(said).toEqual(['Alpha plan', 'Only after the backup']);
      await expect(control(page, 'Answer the decision')).toBeVisible();
      expect(await page.evaluate(() => Object.keys(localStorage).filter(key => key.startsWith('ac.answer.')))).toEqual([]);
    } finally { save?.let(false); await f.closeRouted(page); }
  });

  test('words of a page that closed during their save are counted before their input opens again', async ({ page }) => {
    const { f, thread, question } = await asked(page);
    try {
      await page.evaluate(id => localStorage.setItem(`ac.answer.held.commander.${id}`, JSON.stringify({ keeping: { id: 'never-arrived', body: 'Only after the backup', images: [] } })), question);
      await page.goto(`${f.origin}/agent-company/`);
      const card = page.locator(`[data-decision="${question}"]`);
      await card.locator('a.grounds').tap();
      await expect(card).toContainText('Your saved answer is waiting in the conversation.');
      await expect(card.getByRole('button', { name: 'Later', exact: true })).toHaveCount(0);
      await page.goto(`${f.origin}/agent-company/other/${thread}`);
      await turned(page);
      if (await answer(page).count()) await toMessage(page);
      await expect(control(page, 'Answer the decision · not sent yet')).toBeVisible();
    } finally { await f.closeRouted(page); }
  });

  test('a Send waiting behind a slow Write says that it was not sent when the input turns', async ({ page }) => {
    const { f, said } = await asked(page);
    let save: Awaited<ReturnType<typeof heldSave>> | undefined;
    try {
      await open(page, 'Alpha plan');
      await turned(page);
      save = await heldSave(page);
      await message(page).fill('First');
      await control(page, 'Write').tap();
      await save.arrived;
      await message(page).fill('Second');
      await pane(page).locator('button.send').tap();
      await toAnswer(page);
      save.let(true);
      await expect(pane(page).getByRole('group', { name: 'Written message', exact: true })).toContainText('First');
      await toMessage(page);
      await expect(message(page)).toHaveValue('Second');
      await expect(unkept(page)).toContainText('This was not sent: the input turned or closed while an earlier message was being saved.');
      expect(await said()).toEqual(['Alpha plan']);
    } finally { save?.let(false); await f.closeRouted(page); }
  });

  test('a refused image is told once, can be dismissed and neither holds a choice nor asks for the full board', async ({ page }) => {
    const { f, question } = await asked(page);
    try {
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(refused);
      const told = pane(page).locator('[data-notice="composer-upload"]');
      await expect(told).toBeVisible();
      await told.getByRole('button', { name: 'Dismiss', exact: true }).tap();
      await expect(told).toHaveCount(0);
      await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(refused);
      await expect(told).toBeVisible();
      await page.goto(`${f.origin}/agent-company/`);
      const card = page.locator(`[data-decision="${question}"]`);
      await card.locator('a.grounds').tap();
      await expect(card.getByRole('button', { name: 'Later', exact: true })).toBeEnabled();
      await expect(card.locator('[data-notice="question-saved-answer"]')).toHaveCount(0);
      await page.locator('.composer input[type=file]').setInputFiles(refused);
      await expect(page.locator('.composer [data-notice="composer-upload"]')).toBeVisible();
      await page.evaluate(() => localStorage.setItem('ac.compose.board.main', JSON.stringify({ body: '', images: [], lost: 'An image did not reach the workspace. Attach it again.' })));
      const reads = await recordState(page);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(page.locator('.composer [data-notice="composer-upload"]')).toBeVisible();
      await page.waitForTimeout(1500);
      expect(new Set(reads.map(read => read.view))).toEqual(new Set(['first']));
      await page.locator('.composer').getByRole('button', { name: 'Dismiss', exact: true }).tap();
      await expect.poll(() => page.evaluate(() => localStorage.getItem('ac.compose.board.main'))).toBeNull();
    } finally { await f.closeRouted(page); }
  });

  test('unlabelled sessions keep their plain name, and the grants list tells them apart by ID', async ({ page }) => {
    const { f } = await asked(page);
    try {
      const ids = ['ar-1111-20', 'ar-1111-21'], { source } = (await f.state()).comments[0];
      for (const id of ids) {
        await f.apply('commander', { operation: 'register', session: id, engine: 'codex', provider_session: `p-${id}`, label: id });
        await f.apply('commander', { operation: 'grant', session: id, scope: { kind: 'company' }, capabilities: ['work'], source, reason: 'Work' });
      }
      const named = (await f.state()).sessions.filter(s => ids.includes(s.id)).map(s => s.name);
      expect(named.sort()).toEqual(['Codex worker', 'Codex worker']);
      await page.goto(`${f.origin}/agent-company/other`);
      await page.getByRole('button', { name: /Settings/ }).first().tap();
      const grants = page.locator('.company-settings');
      await grants.getByText('People & responsibility', { exact: true }).tap();
      for (const id of ids) await expect(grants.locator('p', { hasText: 'direct grant' }).filter({ hasText: id })).toHaveText(`Codex worker · ${id} · direct grant`);
    } finally { await f.closeRouted(page); }
  });
});
