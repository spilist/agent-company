import { test, expect, devices, type Page } from '@playwright/test';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { Fixture } from './workspace-fixture.ts';
import { fileFixture } from './files-fixture.ts';

test.use({ channel: 'chromium' });

async function select(page: Page, path: string) {
  await page.getByLabel('Exposed root', { exact: true }).selectOption('source');
  await page.getByRole('button', { name: `${path} `, exact: false }).click();
}

for (const mobile of [false, true]) test.describe(mobile ? 'files: mobile touch emulation' : 'files: desktop', () => {
  test.use(mobile ? { userAgent: devices['Pixel 7'].userAgent, deviceScaleFactor: devices['Pixel 7'].deviceScaleFactor, isMobile: true, hasTouch: true, viewport: { width: 390, height: 844 } } : { viewport: { width: 1440, height: 1000 } });
  test('evidence, roots, native formats, changes and return preserve the conversation', async ({ page, context }, info) => {
    test.setTimeout(60000);
    const f = new Fixture(); const ranges: string[] = []; const errors: string[] = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('response', response => { if (response.status() === 206 && response.url().includes('/files/view/')) ranges.push(response.url()); });
    try {
      await f.start(fileFixture); await f.connect(page); await f.say(page); await f.enroll();
      const receipt = await f.apply('fixture-codex', { operation: 'open', title: 'Inspect fixture files', body: 'Inspect fixture files', requirements: 'Read the exact report, screenshot and code; return to this conversation.\n'.repeat(15), session: 'fixture-codex', consumer: 'commander' });
      const task = receipt.result.object;
      const take = await f.apply('fixture-codex', { operation: 'take', task, expected: f.thread(task).basis.task!.expected });
      await f.apply('fixture-codex', { operation: 'report', task, expected: f.thread(task).basis.task!.expected, sortie: take.result.key, summary: 'Fixture report for browser boundary qualification.', evidence: [{ reference: join(f.directory, 'report.md'), observation: 'Exact-file report' }, { reference: join(f.directory, 'private.jsonl'), observation: 'Unexposed sibling' }] });
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
      await page.getByRole('button', { name: 'Open conversation: Inspect fixture files', exact: true }).click();
      await page.getByRole('button', { name: 'Work & evidence', exact: true }).click();
      const opener = page.getByRole('button', { name: 'Open file', exact: true });
      await expect(opener).toHaveCount(1); await opener.scrollIntoViewIfNeeded();
      const scroll = await page.locator('.pane-body').evaluate(el => el.scrollTop);
      await opener.click(); await expect(page.locator('.file-markdown')).toContainText('Original fixture report');
      await expect(page.getByText('Files · Browser fixture host', { exact: true })).toBeVisible();
      await page.getByRole('button', { name: 'Show source', exact: true }).click(); await expect(page.locator('.source')).toContainText('# Original fixture report');
      await page.getByRole('button', { name: 'Show rendered Markdown', exact: true }).click();
      await page.getByRole('link', { name: 'Private sibling', exact: true }).click(); await expect(page.getByText('This linked file is unavailable or outside the exposed roots.')).toBeVisible();
      await page.getByLabel('Exposed root', { exact: true }).selectOption('picture');
      await expect(page.locator('img.preview')).toBeVisible(); await expect.poll(() => page.locator('img.preview').evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1);
      await page.goBack(); await expect(page.locator('.file-markdown')).toContainText('Original fixture report');
      await select(page, 'nested/'); await page.getByRole('button', { name: 'code.ts text', exact: true }).click();
      await expect(page.locator('.source')).toContainText('export const observed = "original";');
      await writeFile(join(f.directory, 'source/nested/code.ts'), 'export const observed = "changed";\n');
      await page.getByRole('button', { name: 'Refresh observation', exact: true }).click();
      await expect(page.getByText('Changed since this observation.')).toBeVisible(); await expect(page.locator('.source')).toContainText('original');
      await page.getByRole('button', { name: 'Load current version', exact: true }).click(); await expect(page.locator('.source')).toContainText('changed');
      await select(page, 'relative.md'); await expect(page.locator('.file-markdown img')).toHaveCount(1);
      await expect.poll(() => page.locator('.file-markdown img').evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1);
      expect(await page.evaluate(() => 'unsafeFile' in window)).toBe(false); expect(await page.locator('.file-markdown script, .file-markdown iframe').count()).toBe(0);
      await page.getByRole('link', { name: 'Code', exact: true }).click(); await expect(page.locator('.source')).toContainText('changed');
      for (const [file, selector] of [['seek.webm', 'video'], ['seek.wav', 'audio']]) {
        await select(page, file);
        await expect.poll(() => page.locator(selector).evaluate((media: HTMLMediaElement) => Number.isFinite(media.duration) && media.duration > 10)).toBe(true);
        await page.locator(selector).evaluate(async (media: HTMLMediaElement) => { media.muted = true; await media.play(); media.pause(); media.currentTime = 8; });
        await expect.poll(() => page.locator(selector).evaluate((media: HTMLMediaElement) => media.currentTime >= 7.5 && !media.seeking)).toBe(true);
        const nativeUrl = await page.locator(selector).getAttribute('src');
        const ranged = await context.request.get(`${f.origin}${nativeUrl}`, { headers: { Range: 'bytes=100-199' } });
        expect(ranged.status()).toBe(206); expect((await ranged.body()).length).toBe(100);
      }
      await select(page, 'page.pdf'); const popup = page.waitForEvent('popup'); await page.getByRole('link', { name: 'Open PDF', exact: true }).click();
      const pdf = await popup; await expect.poll(() => pdf.url()).toContain('/files/view/');
      await expect.poll(() => pdf.frames().some(frame => frame.url().startsWith('chrome-extension:'))).toBe(true);
      const viewer = pdf.frames().find(frame => frame.url().startsWith('chrome-extension:'))!;
      await expect(viewer.locator('#pageSelector')).toHaveValue('1');
      const pdfBytes = await context.request.get(pdf.url()); expect(pdfBytes.headers()['content-type']).toBe('application/pdf'); expect((await pdfBytes.body()).toString().startsWith('%PDF-1.4')).toBe(true);
      await pdf.screenshot({ path: info.outputPath('native-pdf.png') }); await pdf.close();
      for (const file of ['active.html', 'active.svg', 'unknown.bin']) {
        await select(page, file); const downloading = page.waitForEvent('download'); await page.getByRole('link', { name: 'Download bytes', exact: true }).click();
        expect((await downloading).suggestedFilename()).toBe(file); expect(await page.evaluate(() => 'unsafeFile' in window)).toBe(false);
      }
      await select(page, 'relative.md');
      const oldVersion = await page.locator('.observation span[title]').getAttribute('title');
      await f.stop(); await f.restart();
      await page.getByRole('button', { name: 'Refresh observation', exact: true }).click();
      await expect(page.getByText('Changed since this observation.')).toBeVisible();
      await page.getByRole('button', { name: 'Load current version', exact: true }).click();
      await expect(page.getByText('Changed since this observation.')).toHaveCount(0);
      expect(await page.locator('.observation span[title]').getAttribute('title')).not.toBe(oldVersion);
      await context.setOffline(true); await expect(page.getByText('Offline · showing the last observation.')).toBeVisible({ timeout: 15000 });
      await expect(page.locator('.file-markdown')).toContainText('Relative report');
      await context.setOffline(false);
      await expect(page.getByText('Offline · showing the last observation.')).toHaveCount(0);
      await page.screenshot({ path: info.outputPath('files.png'), fullPage: true });
      await page.getByRole('button', { name: 'Back to conversation', exact: true }).click();
      await expect(page.getByRole('button', { name: 'Work & evidence', exact: true })).toHaveAttribute('aria-pressed', 'true');
      await expect(opener).toBeFocused(); expect(await page.locator('.pane-body').evaluate(el => el.scrollTop)).toBe(scroll);
      expect(await page.locator('.task details').evaluate((el: HTMLDetailsElement) => el.open)).toBe(true);
      expect(ranges.some(url => url.includes('seek.webm'))).toBe(true); expect(ranges.some(url => url.includes('seek.wav'))).toBe(true); expect(errors).toEqual([]);
      await info.attach('browser-scope', { body: JSON.stringify({ engine: await page.context().browser()!.version(), mobile, viewport: page.viewportSize(), ranges }), contentType: 'application/json' });
    } finally { await f.close(); }
  });
  test('Markdown images rebind after reconnect without replacing the observed document', async ({ page }) => {
    const f = new Fixture();
    const reconnect = async () => {
      await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
      await page.getByRole('button', { name: 'Reconnect', exact: true }).first().click();
      await page.locator('.file-login').getByLabel('Access key').fill(f.token);
      await page.locator('.file-login').getByRole('button', { name: 'Reconnect', exact: true }).click();
      await expect(page.getByText('Offline · showing the last observation.')).toHaveCount(0);
    };
    try {
      await f.start(fileFixture); await f.connect(page); await page.getByRole('button', { name: 'Files', exact: true }).click();
      await select(page, 'relative.md');
      const image = page.locator('.file-markdown img');
      await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1);
      const oldImage = await image.getAttribute('src');
      const oldDownload = await page.getByRole('link', { name: 'Download bytes', exact: true }).getAttribute('href');
      const version = await page.locator('.observation span[title]').getAttribute('title');
      const digest = await page.locator('.digest').textContent();
      await reconnect();
      await expect(page.getByRole('link', { name: 'Download bytes', exact: true })).not.toHaveAttribute('href', oldDownload!);
      await page.getByRole('button', { name: 'Show source', exact: true }).click();
      await page.getByRole('button', { name: 'Show rendered Markdown', exact: true }).click();
      await expect(image).not.toHaveAttribute('src', oldImage!);
      await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1);
      expect(new URL((await image.getAttribute('src'))!, f.origin).search).toBe(new URL(oldImage!, f.origin).search);
      await expect(page.locator('.observation span[title]')).toHaveAttribute('title', version!);
      await expect(page.locator('.digest')).toHaveText(digest!);
      const selectedImage = await image.getAttribute('src');
      await page.getByLabel('Exposed root', { exact: true }).selectOption('picture');
      await expect(page.locator('img.preview')).toBeVisible();
      await reconnect();
      await page.goBack();
      await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1);
      await expect(image).not.toHaveAttribute('src', selectedImage!);
      await writeFile(join(f.directory, 'source/relative.md'), '# Changed document\n\n![Local](image.png)');
      await reconnect();
      await expect(page.getByText('Changed since this observation.')).toBeVisible();
      await expect(page.locator('.file-markdown')).toContainText('Relative report');
      await expect(page.locator('.file-markdown')).not.toContainText('Changed document');
      await expect(page.locator('.digest')).toHaveText(digest!);
    } finally { await f.close(); }
  });
});

for (const delayed of ['reserve', 'activate', 'renew']) test(`late ${delayed} response cannot restore reads after Disconnect`, async ({ page, context }) => {
  const f = new Fixture(); let release!: () => void; let held!: () => void;
  const holding = new Promise<void>(done => held = done); const resume = new Promise<void>(done => release = done);
  let id = ''; let closed = false;
  try {
    await f.start(fileFixture); await f.connect(page);
    if (delayed === 'renew') await page.clock.install();
    await page.route('**/api/files/session', async route => {
      const command = route.request().postDataJSON();
      const response = await route.fetch(); const receipt = await response.json();
      if (command.action === 'close') closed = response.ok();
      if (command.action === delayed && !id) { id = receipt.id; held(); await resume; }
      await route.fulfill({ response });
    });
    await page.getByRole('button', { name: 'Files', exact: true }).click();
    await page.getByLabel('Exposed root', { exact: true }).selectOption('picture');
    if (delayed === 'renew') {
      await expect(page.locator('img.preview')).toBeVisible();
      await page.clock.fastForward(14 * 60000 + 1000);
      await page.getByRole('button', { name: 'Refresh observation', exact: true }).click();
    }
    await holding;
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    if (delayed !== 'reserve') await expect.poll(() => closed).toBe(true);
    release(); await expect.poll(() => closed).toBe(true);
    const metadata = await context.request.get(`${f.origin}/agent-company/api/files/entry?root=picture`, { headers: { Authorization: `Bearer ${f.token}` } });
    const version = (await metadata.json()).version;
    const url = `${f.origin}/agent-company/api/files/view/${id}/picture?version=${version}`;
    for (const method of ['GET', 'HEAD']) expect((await context.request.fetch(url, { method, headers: { Range: 'bytes=0-10' } })).status()).toBe(401);
    const native = page.waitForResponse(response => response.url() === url);
    await page.evaluate(url => { const video = document.createElement('video'); video.src = url; video.preload = 'metadata'; document.body.append(video); }, url);
    expect((await native).status()).toBe(401);
    await expect(page.getByText('Offline · showing the last observation.')).toBeVisible();
    await page.getByRole('button', { name: 'Reconnect', exact: true }).first().click();
    await page.locator('.file-login').getByLabel('Access key').fill(f.token); await page.locator('.file-login').getByRole('button', { name: 'Reconnect', exact: true }).click();
    await expect(page.locator('img.preview')).toBeVisible();
  } finally { release?.(); await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
});

test('an unconfirmed remote close remains visible until the same IDs reconcile', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(fileFixture); await f.connect(page); await page.getByRole('button', { name: 'Files', exact: true }).click();
    await page.getByLabel('Exposed root', { exact: true }).selectOption('picture'); await expect(page.locator('img.preview')).toBeVisible();
    await page.route('**/api/files/session', route => route.request().postDataJSON().action === 'close' ? route.abort() : route.continue());
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click(); await expect(page.getByText(/^Remote close unconfirmed/)).toBeVisible();
    expect(await page.evaluate(() => JSON.parse(sessionStorage.getItem('ac.files.pending-close')!).length)).toBe(1);
    await page.unrouteAll(); await page.getByRole('button', { name: 'Reconnect', exact: true }).first().click();
    await page.locator('.file-login').getByLabel('Access key').fill(f.token); await page.locator('.file-login').getByRole('button', { name: 'Reconnect', exact: true }).click();
    await expect(page.getByText(/^Remote close unconfirmed/)).toHaveCount(0); await expect(page.locator('img.preview')).toBeVisible();
  } finally { await f.close(); }
});

test('a delayed inspection renewal cannot replace the newly selected file URL', async ({ page }) => {
  const f = new Fixture(); let releaseRenew!: () => void; let releaseEntry!: () => void;
  let renewed!: () => void; let observing!: () => void; let delivered!: () => void;
  const heldRenew = new Promise<void>(done => renewed = done); const heldEntry = new Promise<void>(done => observing = done);
  const resumedRenew = new Promise<void>(done => releaseRenew = done); const resumedEntry = new Promise<void>(done => releaseEntry = done);
  const renewalDelivered = new Promise<void>(done => delivered = done);
  try {
    await f.start(fileFixture); await f.connect(page); await page.getByRole('button', { name: 'Files', exact: true }).click();
    await select(page, 'image.png'); await expect(page.locator('img.preview')).toBeVisible();
    const expected = await page.locator('img.preview').getAttribute('src');
    await page.getByLabel('Exposed root', { exact: true }).selectOption('picture'); await expect(page.locator('img.preview')).toHaveAttribute('src', /\/picture\?/);
    await page.clock.install();
    await page.route('**/api/files/session', async route => {
      const response = await route.fetch();
      if (route.request().postDataJSON().action === 'renew') { renewed(); await resumedRenew; await route.fulfill({ response }); delivered(); }
      else await route.fulfill({ response });
    });
    await page.clock.fastForward(14 * 60000 + 1000); await heldRenew;
    await page.route('**/api/files/entry?**', async route => {
      const url = new URL(route.request().url());
      if (url.searchParams.get('path') === 'image.png') { const response = await route.fetch(); observing(); await resumedEntry; await route.fulfill({ response }); }
      else await route.continue();
    });
    await select(page, 'image.png'); await heldEntry;
    await expect(page.locator('img.preview')).toHaveAttribute('src', expected!);
    releaseRenew(); await renewalDelivered;
    await page.evaluate(() => new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
    await expect(page.locator('img.preview')).toHaveAttribute('src', expected!);
    releaseEntry();
  } finally { releaseRenew?.(); releaseEntry?.(); await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
});

test('a stale roots response cannot forget a viewer activated after controller restart', async ({ page, context }) => {
  const f = new Fixture(); let release!: () => void; let held!: () => void; let delivered!: () => void;
  const holding = new Promise<void>(done => held = done); const resume = new Promise<void>(done => release = done);
  const completed = new Promise<void>(done => delivered = done); let delay = true;
  const activated: string[] = []; const closed: string[] = [];
  try {
    await f.start(fileFixture); await f.connect(page);
    await page.route('**/api/files/session', async route => {
      const command = route.request().postDataJSON(); const response = await route.fetch(); const receipt = await response.json();
      if (command.action === 'activate' && response.ok()) activated.push(receipt.id);
      if (command.action === 'close' && response.ok()) closed.push(command.id);
      await route.fulfill({ response });
    });
    await page.getByRole('button', { name: 'Files', exact: true }).click();
    await page.getByLabel('Exposed root', { exact: true }).selectOption('picture');
    await expect(page.locator('img.preview')).toBeVisible();
    await page.route('**/api/files/roots', async route => {
      const response = await route.fetch();
      if (delay) { delay = false; held(); await resume; await route.fulfill({ response }); delivered(); }
      else await route.fulfill({ response });
    });
    await page.getByRole('button', { name: 'Refresh observation', exact: true }).click(); await holding;
    await f.stop();
    await writeFile(f.filesConfig!, JSON.stringify({ ...JSON.parse(await readFile(f.filesConfig!, 'utf8')), host: 'Restarted fixture host' }));
    await f.restart(); await select(page, 'image.png');
    await expect(page.locator('img.preview')).toHaveAttribute('src', /\/source\?path=image.png/);
    const current = activated.at(-1)!; expect(current).not.toBe(activated[0]);
    const url = `${f.origin}${await page.locator('img.preview').getAttribute('src')}`;
    release(); await completed;
    await page.evaluate(() => new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
    await expect(page.getByText('Files · Restarted fixture host', { exact: true })).toBeVisible();
    const retained = await page.evaluate(id => JSON.parse(sessionStorage.getItem('ac.files.pending-close')!).includes(id), current);
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    await expect.poll(() => page.evaluate(() => JSON.parse(sessionStorage.getItem('ac.files.pending-close')!).length)).toBe(0);
    const statuses = [];
    for (const method of ['GET', 'HEAD']) statuses.push((await context.request.fetch(url, { method, headers: { Range: 'bytes=0-10' } })).status());
    expect({ retained, closed: closed.includes(current), statuses }).toEqual({ retained: true, closed: true, statuses: [401, 401] });
  } finally { release?.(); await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
});
