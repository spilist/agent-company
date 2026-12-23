import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { kept, message, open, pane, send, shot, started } from './comment-fixture.ts';

test.use({ viewport: { width: 390, height: 664 }, hasTouch: true });
const arriving = (page: Page) => pane(page).getByRole('group', { name: 'Message being written', exact: true });
const said = (page: Page) => pane(page).getByRole('form', { name: 'Message composer', exact: true }).getByRole('status');
const write = (page: Page) => pane(page).getByRole('button', { name: 'Write', exact: true });
/** Holds every draft request until `answer` is called with what the workspace is to say: nothing for its own answer. */
async function held(page: Page) {
  let let_go: (refusal?: string) => void = () => {};
  const gate = () => new Promise<string | undefined>(done => { let_go = done; });
  let waiting = gate(); let asked = 0;
  await page.route('**/api/drafts/**', async route => { asked++; const refusal = await waiting; waiting = gate(); return refusal ? route.fulfill({ status: 503, json: { error: refusal } }) : route.continue(); });
  return { answer: (refusal?: string) => let_go(refusal), asked: () => asked };
}

test('a slow write shows its text as being written at once, keeps what is typed meanwhile apart, and writes nothing twice', async ({ page }, info) => {
  const f = await started(page);
  try {
    const drafts = await held(page);
    await open(page, 'Alpha plan');
    await message(page).fill('Slow to keep');
    await write(page).click();
    await expect(arriving(page)).toContainText('Writing…');
    await expect(arriving(page)).toContainText('Slow to keep');
    await expect(message(page), 'the text left the input at once').toHaveValue('');
    await expect(send(page), 'what is being written counts as something to send').toHaveAccessibleDescription(/Send 1/);
    await message(page).fill('More typed meanwhile');
    await expect.poll(drafts.asked).toBe(1);
    await shot(page, info, 'p664-slow-write-pending');
    expect((await f.state()).drafts).toEqual([]);
    drafts.answer();
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toContainText('Slow to keep');
    await expect(arriving(page)).toHaveCount(0);
    await expect(message(page)).toHaveValue('More typed meanwhile');
    await shot(page, info, 'p664-slow-write-landed');
    await write(page).click();
    await expect(arriving(page)).toContainText('More typed meanwhile');
    drafts.answer();
    await expect(kept(page)).toHaveCount(2);
    expect((await f.state()).drafts!.map(d => d.command.body), 'each text is written once').toEqual(['Slow to keep', 'More typed meanwhile']);

    await message(page).fill('Asked and never answered');
    await write(page).click();
    await expect(arriving(page)).toBeVisible();
    const alpha = (await f.state()).comments.find(c => c.body === 'Alpha plan')!.thread; const beta = (await f.state()).comments.find(c => c.body === 'Beta plan')!.thread;
    expect(await page.evaluate(key => JSON.parse(localStorage.getItem(key)!).keeping.body, `ac.compose.thread.${alpha}`), 'the browser remembers a text whose answer has not come').toBe('Asked and never answered');
    await f.keep('commander', 'landed', 0, { operation: 'comment', thread: beta, body: 'Kept before the page closed' });
    await page.evaluate(key => localStorage.setItem(key, JSON.stringify({ body: '', images: [], keeping: { id: 'landed', body: 'Kept before the page closed', images: [] } })), `ac.compose.thread.${beta}`);
    await page.goto(`${f.origin}/agent-company/main/${beta}`);
    await expect(kept(page)).toContainText('Kept before the page closed');
    await expect(message(page), 'a text the workspace kept does not return to its input').toHaveValue('');
    await page.evaluate(key => localStorage.setItem(key, JSON.stringify({ body: 'typed after', images: [], keeping: { id: 'never-kept', body: 'Asked and never answered', images: [] } })), `ac.compose.thread.${alpha}`);
    await page.goto(`${f.origin}/agent-company/main/${alpha}`);
    await expect(kept(page)).toHaveCount(2);
    await expect(message(page), 'one it never kept does, before what was typed since').toHaveValue('Asked and never answered\ntyped after');
    await page.unroute('**/api/drafts/**');
    await pane(page).getByRole('button', { name: 'Close conversation', exact: true }).click();
    await open(page, 'Beta plan');
    await pane(page).getByRole('button', { name: 'Close conversation', exact: true }).click();
    await open(page, 'Alpha plan');
    await expect(message(page)).toHaveValue('Asked and never answered\ntyped after');
    await message(page).press('Control+End');
    await message(page).pressSequentially(' edited');
    await send(page).click();
    await expect.poll(async () => (await f.state()).comments.filter(c => c.body === 'Asked and never answered\ntyped after edited').map(c => c.thread)).toEqual([alpha]);
  } finally { await f.close(); }
});

test('a write whose answer comes after the page has read it from the workspace shows once', async ({ page }) => {
  const f = await started(page);
  try {
    const { promise: answered, resolve: answer } = Promise.withResolvers<void>();
    await page.route('**/api/drafts/**', async route => { const response = await route.fetch(); await answered; return route.fulfill({ response }); });
    await open(page, 'Alpha plan');
    await message(page).fill('Kept before its answer');
    await write(page).click();
    await expect(kept(page), 'the page reads it from the workspace').toHaveCount(1);
    await expect(arriving(page), 'and no longer shows it as being written').toHaveCount(0);
    answer();
    await expect(send(page)).toHaveAccessibleDescription(/Send 1/);
    await page.waitForTimeout(300);
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toContainText('Kept before its answer');
  } finally { await f.close(); }
});

test('a refused write is said at the input in words, and the text returns to the input before what was typed since', async ({ page }, info) => {
  const f = await started(page);
  try {
    const drafts = await held(page);
    await open(page, 'Alpha plan');
    await message(page).fill('Refused text');
    await write(page).click();
    await expect(arriving(page)).toContainText('Refused text');
    await message(page).fill('typed since');
    drafts.answer('The store is busy.');
    await expect(said(page)).toHaveText('The written message was not kept; it is still in its input. The store is busy.');
    await expect(message(page)).toHaveValue('Refused text\ntyped since');
    await expect(arriving(page)).toHaveCount(0);
    await expect(kept(page)).toHaveCount(0);
    const notice = (await said(page).boundingBox())!; const input = (await message(page).boundingBox())!;
    expect(Math.abs(notice.y - (input.y + input.height)), 'the refusal is beside the input, not under the top bar').toBeLessThan(120);
    await expect(page.locator('.top').getByRole('status'), 'and is said once').toHaveCount(0);
    await shot(page, info, 'p664-refused-write-at-input');
    expect((await f.state()).drafts).toEqual([]);
    await write(page).click();
    drafts.answer();
    await expect(kept(page)).toContainText('Refused text\ntyped since');
    await expect(said(page)).toHaveCount(0);
  } finally { await f.close(); }
});

test('sending stops and says so when an open edit cannot be saved', async ({ page }) => {
  const f = await started(page);
  try {
    const posted = (await f.state()).comments.length;
    const thread = (await f.state()).comments.find(c => c.body === 'Alpha plan')!.thread;
    await f.keep('commander', 'held', 0, { operation: 'comment', thread, body: 'Held as written' });
    await open(page, 'Alpha plan');
    await kept(page).getByRole('button', { name: 'Edit', exact: true }).click();
    const revision = pane(page).getByRole('textbox', { name: 'Edit written message', exact: true });
    await revision.fill('Edited and never saved');
    const commands: unknown[] = [];
    page.on('request', request => { if (request.url().endsWith('/api/commands')) commands.push(request.postDataJSON()); });
    await page.route('**/api/drafts/**', route => route.fulfill({ status: 503, json: { error: 'The store is busy.' } }));
    await send(page).click();
    await expect(said(page)).toHaveText('Nothing was sent: this edit could not be saved. The store is busy.');
    await expect(revision, 'the edit stays open with its text').toHaveValue('Edited and never saved');
    await page.waitForTimeout(500);
    expect(commands, 'nothing left').toEqual([]);
    expect((await f.state()).comments.length).toBe(posted);
    expect((await f.state()).drafts!.map(d => d.command.body)).toEqual(['Held as written']);
    await page.unroute('**/api/drafts/**');
    await send(page).click();
    await expect.poll(async () => (await f.state()).comments.at(-1)!.body).toBe('Edited and never saved');
    await expect(said(page)).toHaveCount(0);
  } finally { await f.close(); }
});

const png = { name: 'photo.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') };

test('image upload progress is readable on a phone while the file is being preserved', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Attach an image here', session: 'fixture-codex' })).result.thread as string;
    await page.setViewportSize({ width: 390, height: 844 });
    await f.connect(page);
    await page.goto(`${f.origin}/agent-company/other/${thread}`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    let release!: () => void;
    const held = new Promise<void>(done => release = done);
    await page.route('**/api/images', async route => { await held; await route.continue(); });
    await pane.getByLabel('Attach images', { exact: true }).setInputFiles(png);
    await expect(pane.getByRole('status').filter({ hasText: 'Uploading image 1 of 1…' })).toBeVisible();
    release();
    await expect(pane.locator('.thumb img')).toBeVisible();
    await expect(pane.getByRole('status').filter({ hasText: 'Uploading image' })).toHaveCount(0);
  } finally { await f.closeRouted(page); }
});

test('long hashes, paths, code and tables in a 390px conversation never create horizontal scrolling', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const original = 'go to goals 는 왜 있는거지? 바로 밑에 잇는데';
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: original, session: 'fixture-codex' })).result.thread as string;
    const longHash = 'a'.repeat(64);
    const longPath = '/srv/agent-company/evidence/landing-587/review-very-long-folder-name/terminal-under-load.log:12345';
    // Both reply bodies are copied from ws-daffb523-db20-453d-8b8b-e840f131f7a2-thread; the premortem notice
    // carries that thread's long task/report/session ids, and the question adds a hash, path, code and table.
    await f.apply('fixture-codex', { operation: 'comment', thread, body: '결정 카드가 많이 쌓이면 휴대폰에서 Goals가 여러 화면 아래로 밀려서 한 번에 건너뛰도록 만든 버튼입니다. 당시 390px 화면에서 결정 10건이면 Goals가 위에서 2,209px 지점에 있었습니다. 현재 코드는 Goals가 화면에 이미 보이는지 확인하지 않고 페이지에 존재하면 버튼을 표시합니다. 그래서 지금처럼 바로 아래에 있을 때는 불필요합니다. 목표 제목과 첫 항목이 이미 보일 때는 숨기는 편이 좋겠습니다.' });
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Goal premortem ws-open-less-waiting-20261210-mission · accepted 190 → 190. Task ws-state-build-c90091feb9610596a0aabb23d34b9f33 report ws-ar-65db0bdbd2793fcf-2-report-bba1bc6177 since 2026-12-18T02:32:03.867Z, judge codex-agent-company. Check the current goal board for the next action before intervening. ' + longHash + ' ' + longPath });
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: `긴 토큰 ${longHash} 확인`, options: ['A'], respondent: 'commander', affects: [], supersedes: null, grounds: `1. Log path ${longPath}\n2. Hash \`${longHash}\`\n\n\`\`\`\n${longPath} ${longHash}\n\`\`\`\n\n| Column | Value |\n|---|---|\n| hash | ${longHash} |` });
    await page.setViewportSize({ width: 390, height: 844 });
    await f.connect(page);
    await page.goto(`${f.origin}/agent-company/other/${thread}`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await pane.getByRole('button', { name: 'Read grounds large' }).click();
    const measure = () => page.evaluate(() => {
      const body = document.querySelector('.pane-body') as HTMLElement;
      const paneEl = document.querySelector('.pane') as HTMLElement;
      const prose = [...document.querySelectorAll<HTMLElement>('.pane-body .prose, .pane-body .grounds')];
      return {
        page: document.documentElement.scrollWidth - innerWidth,
        body: body.scrollWidth - body.clientWidth,
        pane: paneEl ? paneEl.scrollWidth - paneEl.clientWidth : 0,
        widest: Math.max(0, ...prose.map(el => Math.round(el.getBoundingClientRect().right))),
        inner: Math.round(innerWidth),
      };
    });
    const m = await measure();
    expect(m.page, 'no horizontal page scroll').toBeLessThanOrEqual(0);
    expect(m.body, 'conversation body does not scroll sideways').toBeLessThanOrEqual(1);
    expect(m.pane, 'pane does not scroll sideways').toBeLessThanOrEqual(1);
    expect(m.widest).toBeLessThanOrEqual(m.inner + 1);
    await expect(pane).toContainText(longHash);
    await expect(pane).toContainText(longPath);
    await expect(pane.locator('pre, code').filter({ hasText: longPath }).first()).toBeVisible();
  } finally { await f.closeRouted(page); }
});

for (const width of [390, 1280]) {
  test(`the conversation header keeps only Close and an attached receiver's Terminal link at ${width}px`, async ({ page }) => {
    const f = new Fixture();
    try {
      await page.setViewportSize({ width, height: width === 390 ? 844 : 800 });
      await f.start(); await f.connect(page);
      const thread = await f.say(page, 'Open this conversation header.');
      const owner = pane(page).locator('.owner');
      const controls = () => owner.locator('button, a').evaluateAll(els => els.map(el => el.getAttribute('aria-label') ?? el.textContent?.trim() ?? ''));
      let linked = false;
      await page.route('**/api/state*', async route => {
        const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
        const state = await response.json();
        const panes = linked ? { [thread]: { host: 'fixture', pane: '%1' } } : {};
        const seat = { enabled: false, skip: [], version: 0, reason: null, machines: [{ host: 'fixture', local: true, fresh: true, checked_at: Date.now(), agents: [] }] };
        await route.fulfill({ response, json: { ...state, overlord: 'https://overlord.test', seat, panes } });
      });
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await expect(page.getByRole('button', { name: 'Tokens', exact: true })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Machines', exact: true })).toBeVisible();
      expect(await controls()).toEqual(['Close conversation']);
      await expect(owner.getByRole('link', { name: 'Open the terminal', exact: true })).toHaveCount(0);
      linked = true;
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await expect(owner.getByRole('link', { name: 'Open the terminal', exact: true })).toBeVisible();
      expect((await controls()).sort()).toEqual(['Close conversation', 'Open the terminal']);
      await expect(pane(page).getByRole('button', { name: /Show quota panel|Show host panel|Home|Done/ })).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });
}
