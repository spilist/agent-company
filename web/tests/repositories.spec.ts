import { test, expect, type Page } from '@playwright/test';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { products } from '../src/products.ts';
import { readerLinks } from '../src/readerLinks.ts';
import type { Workspace } from '../src/workspace.ts';
import { Fixture, pauseClock } from './workspace-fixture.ts';

test('a goal names other repositories and can return from their work', async ({ browser }) => {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const f = new Fixture();
  try {
    await f.start();
    await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'The terminal belongs to another repository.' });
    const title = 'Reach a running worker';
    await f.apply('commander', { operation: 'open', title, body: 'Follow the board link to the terminal.', requirements: 'Show the link.', session: null, consumer: 'fixture-claude' });
    await f.enroll();
    const initial = await f.state();
    const thread = initial.comments[0].thread;
    const mission = initial.goals[0].mission;
    const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, repository: 'overlord', title: 'Open the terminal', requirements: 'Select the right pane.', consumer: 'fixture-claude', session: null })).result.object;
    const view = await f.state();
    expect(view.goals.map(g => g.repository)).toEqual(['ac']);
    expect(view.goals[0].work.map(w => w.repository)).toEqual(['ac', 'overlord']);
    const workThread = view.threads.find(t => t.target.kind === 'task' && t.target.id === task)!.id;
    await f.apply('fixture-codex', {
      operation: 'frame', thread: workThread, basis: (await f.thread(workThread)).basis, title: 'Terminal handoff',
      summary: 'The terminal opens from the board.', next: 'Check the return trip.', attention: 'none',
      links: [{ kind: 'task', id: initial.goals[0].work[0].task }], evidence: [],
    });
    await f.connect(page);
    const goal = page.locator(`[data-goal="${mission}"]`);
    // The goal pulse names the repository of work that runs outside the goal's own, with no tap.
    await expect(goal.locator(`[data-turn="${task}"]`)).toContainText('in\u00a0overlord');
    await expect(goal.locator(`[data-turn="${initial.goals[0].work[0].task}"]`)).not.toContainText(/\bin\s(?:ac|overlord)\b/);
    await goal.getByRole('link', { name: title, exact: true }).click();
    const row = page.locator('.work').filter({ hasText: 'Open the terminal' });
    await expect(row).toContainText('overlord');
    await expect(row).toBeInViewport();
    await row.getByRole('button').click();
    await expect(page).toHaveURL(`${f.origin}/agent-company/ac/mission:${mission}/${workThread}`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await pane.getByText('Related context · 1').click();
    const related = pane.getByRole('button', { name: /^Open .* board/ });
    await expect(related).toBeVisible();
    expect((await related.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    await related.tap();
    await expect(page).toHaveURL(`${f.origin}/agent-company/ac/mission:${mission}`);
  } finally { await page.close(); await f.close(); }
});

test('the company gathers every repository, a repository zooms in at its own address and an old board address lands on the same place under its repository', async ({ page, browser }) => {
  test.setTimeout(120000);
  const f = new Fixture(); f.commanderLogin = undefined;
  try {
    await f.start();
    await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Overlord is the second repository' });
    const root = `${f.origin}/agent-company/`;
    await f.apply('commander', { operation: 'open', title: 'Name the panes', body: 'Name the panes of every machine.', requirements: '1. Each pane has a name.', session: null, consumer: 'fixture-claude', repository: 'overlord' });
    await f.apply('commander', { operation: 'open', title: 'Keep the board', body: 'Keep the board readable.', requirements: '1. The board reads.', session: null, consumer: 'fixture-claude' });
    const view = await f.state();
    const goal = (title: string) => view.goals.find(g => g.title === title)!;
    expect(goal('Name the panes').repository).toBe('overlord');
    expect(goal('Keep the board').repository).toBe('ac');
    const task = (title: string) => view.threads.find(t => t.target.kind === 'task' && t.target.id === goal(title).work[0].task)!.id;

    await f.connect(page);
    await expect(page).toHaveURL(root);
    for (const slug of ['ac', 'overlord']) await expect(page.getByRole('region', { name: `${slug} repository`, exact: true })).toBeVisible();
    for (const slug of ['ac', 'overlord']) await expect(page.getByRole('region', { name: `${slug} repository`, exact: true })).toContainText('1 open goal');
    await expect(page.getByRole('region', { name: 'ac repository', exact: true })).not.toContainText('Keep the board');
    await expect(page.getByRole('region', { name: 'overlord repository', exact: true })).not.toContainText('Name the panes');

    await page.getByRole('region', { name: 'overlord repository', exact: true }).getByRole('link', { name: 'overlord', exact: true }).click();
    await expect(page).toHaveURL(`${root}overlord`);
    await expect(page.getByRole('heading', { level: 1, name: 'overlord', exact: true })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Name the panes whiteboard', exact: true })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Keep the board whiteboard', exact: true })).toHaveCount(0);
    await expect(page.getByRole('region', { name: 'Terminals whiteboard', exact: true })).toBeVisible();
    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'overlord', exact: true })).toBeVisible();

    await page.getByRole('link', { name: 'Name the panes', exact: true }).first().click();
    await expect(page).toHaveURL(`${root}overlord/mission:${goal('Name the panes').mission}`);
    await page.locator(`article[data-thread="${task('Name the panes')}"] .note-content`).click();
    const post = `overlord/mission:${goal('Name the panes').mission}/${task('Name the panes')}`;
    await expect(page).toHaveURL(`${root}${post}`);

    // An address of the company's earlier shape lands on the same post-it and is replaced by the new one.
    const phone = await browser.newContext({ extraHTTPHeaders: {} }).then(c => c.newPage());
    await phone.goto(root);
    await phone.getByLabel('Access key', { exact: true }).fill(f.token);
    await phone.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(phone.getByRole('region', { name: 'ac repository', exact: true })).toBeVisible();
    await phone.goto(`${root}mission:${goal('Name the panes').mission}/${task('Name the panes')}`);
    await expect(phone.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('Name the panes');
    await expect(phone).toHaveURL(`${root}${post}`);
    await phone.goto(`${root}mission:${goal('Keep the board').mission}`);
    await expect(phone).toHaveURL(`${root}ac/mission:${goal('Keep the board').mission}`);
    await expect(phone.getByRole('heading', { level: 1, name: 'Keep the board', exact: true })).toBeVisible();
    await phone.goto(`${root}ac`);
    await expect(phone.getByRole('heading', { level: 1, name: 'ac', exact: true })).toBeVisible();
    await phone.goto(`${root}nowhere`);
    await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toBeVisible();
    await phone.goto(`${root}overlord/mission:${goal('Keep the board').mission}`);
    await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toBeVisible();

    // The main links list each repository's documents under its own name.
    await phone.goto(root);
    await phone.getByRole('button', { name: 'Links', exact: true }).click();
    const tree = phone.getByRole('navigation', { name: 'Reading' });
    await tree.getByText('Documents', { exact: true }).click();
    await tree.getByText('overlord / docs', { exact: true }).click();
    await expect(tree.getByText('The panes of every machine.')).toBeVisible();
    await tree.getByRole('link', { name: 'Panes.md' }).click();
    await expect(phone.getByRole('article', { name: 'Repository document' })).toContainText('The panes of every machine.');
    await expect(phone).toHaveURL(root + '?read=file&repo=overlord&path=docs%2FPanes.md');
    await phone.getByRole('link', { name: '← Links' }).click();
    await expect(tree).toBeVisible();
  } finally { await f.close(); }
});

test('repository release request waits for settings and carries the verified revision on a phone', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 844 });
    await f.connect(page);
    await page.getByRole('region', { name: 'ac repository' }).getByRole('link', { name: 'ac', exact: true }).click();
    await page.getByText('Release targets and settings').click();
    await page.getByRole('button', { name: 'Add target' }).click();
    await page.getByLabel('Destination', { exact: true }).fill('preview');
    await page.getByLabel('Execution host').fill('fixture-host');
    await page.getByLabel('Executor session').selectOption('fixture-codex');
    await page.getByRole('button', { name: 'Add setting' }).click();
    await page.getByLabel('Setting name').fill('SITE');
    // Words this browser does not store hold a version reload, also after they lose the focus.
    let reloads = 0; page.on('request', r => { if (r.isNavigationRequest()) reloads++; });
    await page.route('**/_app/version.json', route => route.fulfill({ json: { version: 'a'.repeat(40) } }));
    await page.getByLabel('Setting name').blur();
    await expect(page.getByText('New version ready', { exact: true })).toBeVisible();
    await page.waitForTimeout(400);
    expect(reloads).toBe(0);
    await page.unroute('**/_app/version.json');
    const save = page.getByRole('button', { name: 'Save target' });
    await save.click();
    const request = page.getByRole('button', { name: 'Request release to preview' });
    await expect(request).toBeDisabled();
    await page.getByRole('button', { name: 'Edit target' }).click();
    await page.getByRole('checkbox', { name: 'Ready', exact: true }).check();
    await save.click();
    await expect(request).toBeEnabled();
    const revision = 'a'.repeat(40);
    await page.getByLabel('Verified commit').fill(revision);
    await request.click();
    await expect(page.getByText(revision)).toBeVisible();
    expect((await f.state()).repositories[0].release_targets?.preview).toMatchObject({
      revision, host: 'fixture-host', executor: 'fixture-codex', status: 'requested', settings: { SITE: true }
    });
    await page.getByRole('button', { name: 'Withdraw request to preview' }).click();
    await expect(request).toBeEnabled();
    expect((await f.state()).repositories[0].release_targets?.preview.status).toBe('idle');
  } finally { await f.close(); }
});

for (const width of [390, 1280]) test.describe(`document folders at ${width}px`, () => {
  const phone = width === 390;
  test.use({ viewport: { width, height: phone ? 844 : 800 }, hasTouch: phone, isMobile: phone, colorScheme: phone ? 'dark' : 'light' });

  if (phone) test('reconnect a reader after its first board request fails', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      // Freeze polling before the first workspace mounts, including the page we leave.
      await pauseClock(page);
      await f.connect(page);
      const thread = await f.say(page, 'Read this conversation.');
      await f.enroll();
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis,
        title: 'Reader guide', markdown: 'Read this guide.', critique: { required: 0, reason: 'Routine fixture', exception: null } });
      const wiki = await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest });
      const question = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis,
        body: 'Read this decision?', options: ['Yes'], respondent: 'commander', affects: [], supersedes: null });
      for (const [query, content] of [
        [`read=thread&id=${thread}`, 'Read this conversation.'],
        [`wiki=${wiki.key}`, 'Read this guide.'],
        [`read=decision&id=${question.key}`, 'Read this decision?'],
      ]) {
        const url = f.origin + '/agent-company/?' + query;
        const credentials: string[] = [];
        await page.route('**/api/state', route => {
          credentials.push(route.request().headers().authorization);
          return credentials.length === 1 ? route.fulfill({ status: 503 }) : route.continue();
        });
        await page.goto(url);
        const notice = page.getByRole('status').filter({ hasText: 'Workspace unavailable (503).' });
        await expect(notice).toBeVisible();
        await expect(page.getByText(/Loading…|showing last observation/)).toHaveCount(0);
        const key = 'Bearer ' + f.token;
        expect(credentials).toEqual([key]);
        await notice.getByRole('button', { name: 'Reconnect' }).click();
        await expect(page.getByRole('article')).toContainText(content);
        expect(credentials).toEqual([key, key]);
        await expect(page).toHaveURL(url);
        await expect(notice).toHaveCount(0);
        await page.unroute('**/api/state');
      }
    } finally { await f.close(); }
  });

  test('open a nested design and return to its row', async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      await f.documentPreview(page);
      await f.connect(page);
      await page.getByRole('button', { name: 'Links', exact: true }).click();
      const tree = page.getByRole('navigation', { name: 'Reading' });
      await tree.getByText('Documents', { exact: true }).click();
      const root = tree.getByText('ac / docs', { exact: true });
      const design = tree.getByText('design', { exact: true });
      const guide = tree.getByRole('link', { name: 'Workspace Visual Language.md' });
      await expect(design).toBeVisible();
      await expect(guide).toBeHidden();
      await root.click();
      await expect(design).toBeHidden();
      await root.click();
      await tree.getByText('adr', { exact: true }).click();
      const decision = tree.getByRole('link', { name: 'State Ownership.md' });
      await expect(decision).toHaveAccessibleDescription(/SQLite owns/);
      const name = (await decision.getByText('State Ownership.md').boundingBox())!;
      const preview = decision.getByText(/SQLite owns/);
      if (phone) {
        await expect(preview).toBeHidden();
        expect(await preview.evaluate(span => {
          const row = span.parentElement!;
          const height = row.offsetHeight;
          span.remove();
          const difference = height - row.offsetHeight;
          row.append(span);
          return difference;
        })).toBe(0);
      } else {
        const box = (await preview.boundingBox())!;
        expect(box.height).toBeLessThan(2 * name.height);
        expect(box.x - name.x - name.width).toBeLessThan(name.height);
      }
      await expect(guide).toBeHidden();
      expect(await tree.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
      await page.screenshot({ path: info.outputPath('folders.png') });
      await design.click();
      await expect(guide).toBeVisible();
      // A stored change redraws the folders and a new version reloads the page; the reader keeps the open lists and the row.
      await guide.evaluate(link => link.scrollIntoView({ block: 'center' }));
      const row = (await guide.boundingBox())!.y;
      const redrawn = page.waitForResponse(r => r.url().endsWith('/api/state') && r.request().headers()['ac-view'] === 'board' && r.status() === 200);
      await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Change the board while it is read.' });
      await (await redrawn).finished();
      await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
      expect((await guide.boundingBox())?.y).toBeCloseTo(row, 0);
      let change = true;
      await page.route('**/_app/version.json', route => change ? route.fulfill({ json: { version: 'a'.repeat(40) } }) : route.continue());
      const reload = page.waitForEvent('load');
      page.once('framenavigated', () => { change = false; });
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await reload;
      await expect.poll(async () => (await guide.boundingBox())?.y).toBeCloseTo(row, 0);
      const start = await page.evaluate(() => performance.timeOrigin);
      if (phone) await guide.tap();
      else await guide.click();
      await expect(page.getByRole('article', { name: 'Repository document' })).toContainText('Checkout · ac / docs/design/Workspace Visual Language.md');
      await expect(page.locator('.markdown')).toContainText('Shared edges and surfaces');
      expect(await page.evaluate(() => performance.timeOrigin)).toBe(start);
      await page.goBack();
      await expect(guide).toBeInViewport();
      await expect(guide).toBeFocused();
      // Back can load the page again; the other folder the reader opened stays open too.
      await expect(decision).toBeVisible();
      await page.screenshot({ path: info.outputPath('return.png') });
      // A folder closed after coming back stays closed when the reader leaves again by Forward.
      await tree.getByText('adr', { exact: true }).click();
      await expect(decision).toBeHidden();
      await page.goForward();
      await expect(page.locator('.markdown')).toContainText('Shared edges and surfaces');
      expect(await page.evaluate(() => performance.timeOrigin)).toBe(start);
      await page.goBack();
      await expect(guide).toBeInViewport();
      await expect(guide).toBeFocused();
      await expect(decision).toBeHidden();
    } finally { await f.close(); }
  });
});

test.describe('checkout reader', () => {
  const path = '/agent-company/?read=file&repo=overlord&path=docs%2FPanes.md';
  const source = '# Panes\n\nA **passage** with [relative](Install.md) and `Reading list`.  \n\n## Next\n\n## Details\n\n' + 'More details.\n\n'.repeat(80);

  async function documents(f: Fixture) {
    await f.start();
    await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Second checkout' });
    const docs = join(f.directory, 'overlord', 'docs');
    await writeFile(join(docs, 'Panes.md'), source);
    await writeFile(join(docs, 'Install.md'), 'Other passage.');
  }

  test('read and copy while the board is held, then gain links without losing the passage', async ({ page, context }) => {
    const f = new Fixture();
    const board = Promise.withResolvers<void>();
    try {
      await documents(f);
      await context.grantPermissions(['clipboard-read', 'clipboard-write']);
      await f.connect(page);
      const thread = await f.say(page, 'Review the reading list.');
      await f.enroll();
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis,
        title: 'Reading list', markdown: '[Panes](' + path + ')', critique: { required: 0, reason: 'Routine fixture', exception: null } });
      await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest });
      let reads = 0;
      page.on('request', request => { if (request.url().includes('/api/repo-file?')) reads++; });
      await page.route('**/api/state', async route => { await board.promise; await route.continue(); });
      await page.goto(f.origin + path);
      await expect(page.getByRole('navigation', { name: 'Contents' })).toBeVisible();
      await expect(page.getByRole('link', { name: 'relative' })).toHaveAttribute('href', path.replace('Panes', 'Install'));
      await page.getByRole('button', { name: 'Copy Markdown' }).click();
      await expect(page.getByRole('status').filter({ hasText: 'Copied' })).toBeVisible();
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(source);
      const stage = page.locator('.reader-stage');
      const scroll = await stage.evaluate(el => {
        getSelection()!.selectAllChildren(el.querySelector('.markdown p')!);
        el.scrollTop = 200;
        return el.scrollTop;
      });
      expect(scroll).toBeGreaterThan(0);
      board.resolve();
      await expect(page.getByRole('region', { name: 'Linked from' })).toContainText('Reading list');
      expect(await page.evaluate(() => getSelection()?.toString())).toContain('passage');
      expect(await stage.evaluate(el => el.scrollTop)).toBe(scroll);
      await page.evaluate(() => getSelection()!.removeAllRanges());
      await expect(page.locator('.markdown code a')).toHaveText('Reading list');
      expect(reads).toBe(1);
    } finally { board.resolve(); await f.close(); }
  });

  test('manual copy and pending denial belong only to the open authorized file', async ({ page }) => {
    const f = new Fixture();
    try {
      await documents(f);
      await f.connect(page);
      await page.goto(f.origin + path);
      const copy = page.getByRole('button', { name: 'Copy Markdown' });
      const field = page.getByLabel('Markdown source');
      await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: {
        writeText: () => Promise.reject(new Error('Denied'))
      }, configurable: true }));
      await copy.click();
      await expect(field).toHaveValue(source);
      expect(await field.evaluate((el: HTMLTextAreaElement) => el.value.slice(el.selectionStart, el.selectionEnd))).toBe(source);
      await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: {
        writeText: () => new Promise((_, reject) => window.addEventListener('deny', () => reject(new Error('Denied')), { once: true }))
      } }));
      await copy.click();
      await page.getByRole('link', { name: 'relative' }).click();
      await expect(page.locator('.markdown')).toHaveText('Other passage.');
      await page.evaluate(() => window.dispatchEvent(new Event('deny')));
      await expect(field).toHaveCount(0);
      await copy.click();
      await page.route('**/api/state', route => route.fulfill({ status: 401 }));
      await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
      const login = page.getByLabel('Access key', { exact: true });
      await expect(login).toBeVisible();
      await page.evaluate(() => window.dispatchEvent(new Event('deny')));
      await expect(field.or(copy).or(page.locator('.markdown'))).toHaveCount(0);
      await page.unroute('**/api/state');
      let reads = 0;
      await page.route('**/api/repo-file?*', route => { reads++; return route.fulfill({ status: 403 }); });
      await login.fill(f.token);
      await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
      await expect(login).toBeVisible();
      expect(reads).toBe(0);
      await page.getByRole('button', { name: 'Connect', exact: true }).click();
      await expect(page.getByRole('alert')).toContainText('403');
      await expect(field.or(copy).or(page.locator('.markdown'))).toHaveCount(0);
    } finally { await f.close(); }
  });
});

test('modified document clicks keep their native action and leave no return target', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    await page.getByRole('button', { name: 'Links', exact: true }).click();
    const tree = page.getByRole('navigation', { name: 'Reading' });
    await tree.getByText('Documents', { exact: true }).click();
    const file = tree.getByRole('link', { name: 'Decisions.md', exact: true });
    await file.focus();
    const intercepted = await file.evaluate(link => {
      const results: boolean[] = [];
      for (const modifier of [{ metaKey: true }, { ctrlKey: true }, { shiftKey: true }, { altKey: true }, { button: 1 }]) {
        // Observe the final click state before suppressing the browser's tab, window or download.
        window.addEventListener('click', event => {
          results.push(event.defaultPrevented);
          event.preventDefault();
        }, { once: true });
        link.dispatchEvent(new MouseEvent('click', { ...modifier, bubbles: true, cancelable: true }));
      }
      return results;
    });
    expect(intercepted).toEqual([false, false, false, false, false]);
    await page.reload();
    await expect(tree).toBeVisible();
    await expect(file).toBeHidden();
  } finally { await f.close(); }
});

test('a version reload saved for another account restores nothing of it', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const kept = (actor: string | null) => page.evaluate(actor => sessionStorage.setItem('ac.release.position', JSON.stringify({ url: location.href, actor, view: 'links' })), actor);
    const links = page.getByRole('region', { name: 'Links', exact: true });
    for (const other of ['fixture-codex', null]) {
      await kept(other);
      await page.reload();
      await f.whole(page);
      await expect(links).toBeHidden();
      expect(await page.evaluate(() => sessionStorage.getItem('ac.release.position'))).toBeNull();
    }
    await kept('commander');
    await page.reload();
    await expect(links).toBeVisible();
  } finally { await f.close(); }
});

test('a phone first view names its account in the position kept for a version reload', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    await page.goto(f.origin + '/agent-company/');
    await expect(page.getByRole('button', { name: 'Open goals and conversations', exact: true })).toBeVisible();
    // Read the position as the reloaded page starts, before the page consumes it.
    await page.addInitScript(() => { (window as { kept?: string | null }).kept = sessionStorage.getItem('ac.release.position'); });
    let change = true;
    await page.route('**/_app/version.json', route => change ? route.fulfill({ json: { version: 'a'.repeat(40) } }) : route.continue());
    const reload = page.waitForEvent('load');
    page.once('framenavigated', () => { change = false; });
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await reload;
    const kept = await page.evaluate(() => (window as { kept?: string | null }).kept);
    expect(JSON.parse(kept!).actor).toBe('commander');
  } finally { await context.close(); await f.close(); }
});

test('Back does not restore the same document address under a different account', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const state = await f.state();
    state.actor = 'fixture-codex';
    state.files = f.origin + '/files';
    await page.route('**/api/state', route => route.fulfill({ json: state }));
    await page.route('**/files?*', route => route.fulfill({ contentType: 'text/html', body: 'File opened' }));
    await f.connect(page);
    await page.getByRole('button', { name: 'Links', exact: true }).click();
    const tree = page.getByRole('navigation', { name: 'Reading' });
    const expand = tree.getByText('Documents', { exact: true });
    await expand.click();
    const file = tree.getByRole('link', { name: 'Decisions.md', exact: true });
    const original = await file.getAttribute('href');
    await file.click();
    await expect(page.getByText('File opened')).toBeVisible();
    state.actor = 'fixture-claude';
    await page.goBack();
    await expect(tree).toBeVisible();
    await expect(file).toBeHidden();
    await expand.click();
    await expect(file).toHaveAttribute('href', original!);
  } finally { await f.close(); }
});

// The commander's photograph: every goal belongs to ac, overlord's work hangs under an ac goal,
// terminal-kit has only accepted work for that goal (overlord's shape on the live board), a fourth
// product has nothing, and the board of everything else holds most conversations.
async function skewed(f: Fixture) {
  for (const slug of ['overlord', 'terminal-kit', 'blog']) await f.apply('commander', { operation: 'repository', slug, remote: null, reason: 'Another product of the company.' });
  const open = async (title: string) => (await f.apply('commander', { operation: 'open', title, body: title, requirements: '1. It reads.', session: null, consumer: 'commander' })).result.object as string;
  const board = await open('Keep the board readable');
  await f.enroll();
  const phone = await open('Find my turn on the phone');
  // Every new task belongs to the phone goal. Only its conversation basis can change here.
  const mission = (await f.state()).journal.tasks.find(t => t.id === phone)!.mission;
  const work = async (title: string, repository: string, consumer = 'commander') =>
    (await f.apply('fixture-codex', { operation: 'work', thread: phone, basis: (await f.thread(phone)).basis, mission, mission_revision: 1, repository, title, requirements: '1. It holds.', consumer, session: null })).result.object as string;
  const report = async (task: string) => {
    const take = await f.apply('fixture-codex', { operation: 'take', task, expected: (await f.thread(task)).basis.task!.expected });
    return (await f.apply('fixture-codex', { operation: 'report', task, expected: (await f.thread(task)).basis.task!.expected, sortie: take.result.key, summary: 'Delivered.', evidence: [{ reference: 'fixture', observation: 'Observed.' }] })).result.key as string;
  };
  const accept = async (task: string) => { const reported = await report(task); return f.apply('commander', { operation: 'assess', task, expected: (await f.thread(task)).basis.task!.expected, report: reported, verdict: 'accept', summary: 'Inspected.', evidence: [{ reference: 'fixture', observation: 'Counterexample: Nothing changed.\nRuled out by reading the result.' }] }); };
  const ask = async (thread: string, body: string) => f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options: ['Yes', 'No'], respondent: 'commander', affects: [], supersedes: null });
  const contrast = await work('Terminal contrast in light mode', 'overlord');
  const upstream = await work('Upstream the security fix', 'overlord');
  const lag = await work('Measure overlord input lag', 'overlord', 'fixture-claude');
  await f.apply('commander', { operation: 'grant', session: 'fixture-claude', scope: { kind: 'target', key: `task:${lag}` }, capabilities: ['assess'], source: (await f.state()).comments[0].source, reason: 'Designated reviewer may assess this task.' });
  const asked = await work('Choose the overlord keyboard', 'overlord');
  const kit = [await work('Kit colours', 'terminal-kit'), await work('Kit fonts', 'terminal-kit')];
  await accept(contrast); await accept(upstream); for (const task of kit) await accept(task);
  // A goal closed with its question still open stays in the overview.
  await ask(board, 'Keep the old board address?'); await accept(board);
  const boardMission = (await f.state()).journal.tasks.find(t => t.id === board)!.mission;
  const boardGoal = (await f.state()).goals.find(g => g.mission === boardMission)!;
  await f.apply('commander', { operation: 'conclude_goal', mission: boardMission, mission_revision: 1, work_key: boardGoal.work_key!, outcome: 'achieved', reason: 'The board is readable.', evidence: [{ reference: 'browser fixture', observation: 'Checked the board.' }] });
  for (const title of ['Fold the retro', 'Name the areas', 'Keep links']) await accept(await work(title, 'ac'));
  await report(lag);
  // This conversation needs the viewer's attention while a different session judges it.
  await f.apply('fixture-codex', { operation: 'frame', thread: lag, basis: (await f.thread(lag)).basis, title: 'Input lag', summary: 'Review the measurement.', next: 'Check the timing.', attention: 'commander', links: [], evidence: [] });
  const mine = await work('Review terminal focus', 'overlord');
  await report(mine);
  await ask(asked, 'Which keyboard does the terminal keep?');
  for (let i = 1; i <= 6; i++) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Retro ${i}`, session: 'fixture-codex' });
  return { board, phone, contrast, upstream, lag, mine, asked, kit };
}

const region = (page: Page, name: string) => page.getByRole('region', { name, exact: true });

test('the company shows each product with its decisions, owners, linked work and latest acceptances without entering it', async ({ browser }, info) => {
  test.setTimeout(180000);
  const f = new Fixture();
  try {
    await f.start();
    const t = await skewed(f);
    const view = await f.state();
    expect(new Set(view.interpretations.filter(i => i.kind === 'work').map(i => i.thread))).toEqual(new Set([t.phone]));
    // Each goal stays with ac; the work run elsewhere is counted once, where it ran.
    expect(view.goals.map(g => g.repository)).toEqual(['ac', 'ac']);
    expect(view.goals.find(g => g.title === 'Find my turn on the phone')!.met).toBe(7);
    expect(view.goals.find(g => g.title === 'Keep the board readable')!.closed).toBe(true);
    expect(view.decisions!.map(d => d.repository)).toEqual(['ac', 'overlord']);
    for (const task of [t.mine, t.lag]) expect(view.threads.find(row => row.id === task)!.status.needs_me).toBe(true);
    expect(view.waiting).toContainEqual(expect.objectContaining({ kind: 'work', thread: t.mine, session: view.actor }));
    expect(view.waiting).toContainEqual(expect.objectContaining({ kind: 'work', thread: t.lag, session: 'fixture-claude' }));
    // For a session viewer, a separate commander wait must not read as another “You”.
    const judge = products({ ...view, actor: 'fixture-claude' });
    const judged = judge.find(p => p.slug === 'overlord')!;
    expect(judged.accepted.find(item => item.work.task === t.contrast)!.accepted?.by).toBe('Commander');
    expect(judged.owners).toEqual([
      { who: 'You', count: 3 }, { who: 'Commander', count: 1 },
    ]);
    for (const label of ['You', 'Commander', 'Unassigned']) {
      const named = products({ ...view, sessions: view.sessions.map(s => s.id === 'fixture-claude' ? { ...s, label, name: undefined } : s) });
      expect(named.find(p => p.slug === 'overlord')!.owners).toContainEqual({ who: `${label} (fixture-claude)`, count: 1 });
    }
    // If both reports go to distinct sessions with the same label, keep both counts.
    for (const same of [{ label: 'Reviewer', name: undefined }, { label: 'Codex', name: 'Reviewer' }]) {
      const peers = products({ ...view,
        sessions: view.sessions.map(session => ({ ...session, ...same })),
        waiting: view.waiting!.map(row => row.thread === t.mine ? { ...row, session: 'fixture-codex' } : row),
      });
      const owners = peers.find(p => p.slug === 'overlord')!.owners;
      expect(owners).toHaveLength(3);
      expect(owners).toEqual(expect.arrayContaining([
        { who: 'You', count: 3 }, { who: 'Reviewer (fixture-codex)', count: 1 }, { who: 'Reviewer (fixture-claude)', count: 1 },
      ]));
    }
    {
      const [width, height, touch] = [390, 844, true] as const;
      const context = await browser.newContext({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
      const page = await context.newPage();
      await f.connect(page);
      const overlord = region(page, 'overlord repository'), ac = region(page, 'ac repository'), kit = region(page, 'terminal-kit repository'), blog = region(page, 'blog repository');
      // Decisions come first, then goals with their pulse, then products.
      const top = async (name: string) => (await page.locator('main').getByRole('region', { name, exact: true }).boundingBox())!.y;
      expect(await top('Decisions waiting for you')).toBeLessThan(await top('Goals'));
      expect(await top('Goals')).toBeLessThan(await top('ac repository'));
      // Linked work that its goal's pulse draws above is not listed again on the product.
      const pulsed = new Set(view.goals.flatMap(g => g.pulse?.turns.map(turn => turn.task) ?? []));
      const linked = products(view).find(p => p.slug === 'overlord')!.running.filter(r => r.place === 'linked' && !pulsed.has(r.work.task));
      // overlord has no goal of its own, yet shows its decision, its judge and the work it ran for ac.
      await expect(overlord).toContainText('0 open goals · 5 conversations');
      await expect(overlord.locator('[data-next]')).toHaveText('Waiting on You 3 · Claude worker 1');
      await expect(overlord.locator('[data-linked] li')).toHaveCount(linked.length);
      expect(pulsed.has(t.lag)).toBe(true);
      await expect(page.locator(`main [data-task="${t.lag}"], main [data-turn="${t.lag}"]`)).toHaveCount(1);
      await expect(page.locator(`.goals [data-turn="${t.lag}"]`)).toHaveAttribute('data-who', 'fixture-claude');
      await expect(page.locator(`.goals [data-turn="${t.lag}"]`)).toContainText('to assess the report');
      await expect(overlord.locator('[data-accepted] li')).toHaveCount(2);
      await expect(overlord.locator(`[data-accepted] [data-task="${t.contrast}"]`)).toContainText(/accepted .* by You · for Find my turn on the phone in ac/);
      // ac counts its goals, the closed one still awaiting a decision, and its own acceptances only.
      await expect(ac).toContainText('1 open goal · 1 closed with open questions');
      // ac's own open goal is drawn above with its pulse (Lean `productDetail`): no waits line and no accepted rows until asked.
      await expect(ac.locator('[data-next]')).toHaveCount(0);
      await expect(ac.locator('[data-accepted]')).toHaveCount(0);
      await ac.getByRole('button', { name: '4 accepted here ▸', exact: true }).click();
      await expect(ac).toContainText('4 accepted here');
      await expect(ac.locator('[data-accepted] li')).toHaveCount(3);
      await page.locator('.products').screenshot({ path: info.outputPath(`products-default-${width}.png`) });
      await expect(ac.locator(`[data-task="${t.contrast}"]`)).toHaveCount(0);
      await ac.getByRole('button', { name: 'Show 1 more', exact: true }).click();
      await expect(ac.locator('[data-accepted] li')).toHaveCount(4);
      // A product with only accepted work for another product's goal is one line that still opens all of it.
      await expect(kit).toContainText(/No open goal or work · Accepted Kit (colours|fonts) .* · for Find my turn on the phone in ac/);
      await expect(kit).toHaveClass(/quiet/);
      await kit.screenshot({ path: info.outputPath(`kit-default-${width}.png`) });
      await kit.getByRole('button', { name: 'All 2 accepted here', exact: true }).click();
      await expect(kit.locator('[data-accepted] li')).toHaveCount(2);
      // Every accepted task is listed once across the products: as many as the goals have met.
      expect(await page.locator('.products [data-accepted] li').count()).toBe(view.goals.reduce((n, g) => n + g.met, 0));
      // A product with nothing is one line.
      await expect(blog).toContainText('No open goal or work');
      expect((await blog.boundingBox())!.height).toBeLessThan(100);
      // Conversations outside the products are folded.
      const other = region(page, 'Everything else whiteboard');
      const fold = other.locator('details');
      // A scheduled retro can arrive during this test. Read the label and its rows together.
      const [label, count] = await fold.evaluate(el => [el.querySelector('summary')?.textContent, el.querySelectorAll('a').length] as const);
      expect(label).toBe(`${count} conversations`);
      await page.locator('.products').screenshot({ path: info.outputPath(`products-${width}.png`) });
      await other.screenshot({ path: info.outputPath(`other-${width}.png`) });
      await fold.locator('summary').click();
      for (let i = 1; i <= 6; i++) await expect(fold.getByRole('link', { name: new RegExp(`^Retro ${i}\\b`) })).toBeVisible();
      // The open-goal count goes to that product's goals in Goals.
      await ac.getByRole('button', { name: /^1 open goal/ }).click();
      await expect(page.locator(`.goals [data-goal="${view.goals.find(g => !g.closed)!.mission}"]`)).toBeInViewport();
      // A linked row opens the original conversation of its work, with the report and its acceptance.
      await overlord.locator(`[data-accepted] [data-task="${t.contrast}"] a`).click();
      const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
      await expect(pane).toContainText('Terminal contrast in light mode');
      await expect(pane).toContainText('accept · Inspected.');
      await page.screenshot({ path: info.outputPath(`conversation-${width}.png`) });
      // Inside a product the rows of the work run there are listed, and not inside the goal's product.
      await page.goto(`${f.origin}/agent-company/overlord`);
      await expect(page.locator('[data-decision]')).toHaveCount(1);
      await expect(page.getByRole('region', { name: 'Waiting', exact: true })).toContainText('Measure overlord input lag');
      await page.goto(`${f.origin}/agent-company/ac`);
      await expect(page.locator('[data-decision]')).toHaveCount(1);
      await expect(page.getByRole('region', { name: 'Waiting', exact: true })).toHaveCount(0);
      // When only the later acceptance lost its assessment, the dated one is not called the latest.
      const [later, earlier] = products(view).find(p => p.slug === 'terminal-kit')!.accepted;
      expect(earlier.accepted!.at <= later.accepted!.at).toBe(true);
      // The server dates acceptance (Lean `datesAcceptance`), so a lost assessment is a work row without `accepted`.
      const undate = (which: (task: string) => boolean) => view.goals.map(g => ({ ...g, work: g.work.map(w => which(w.task) ? { ...w, accepted: undefined } : w) }));
      const held = view.waiting!.map(row => row.kind === 'work' && row.task === t.lag ? { ...row, held: true } : row);
      expect(products({ ...view, waiting: held }).find(p => p.slug === 'overlord')).toMatchObject({ held: 1, queued: 0 });
      const step = 'Check publication';
      const waiting = view.waiting!.map(row => row.kind === 'work' && row.task === t.lag ? { ...row, queued: true, standing: step } : row);
      const goals = structuredClone(undate(task => task === later.work.task));
      for (const goal of goals) {
        for (const work of goal.work) if (work.task === t.lag) Object.assign(work, { queued: true, standing: step });
        for (const turn of goal.pulse?.turns ?? []) if (turn.task === t.lag) Object.assign(turn, { next: 'queue', step });
      }
      await page.route('**/api/state', route => route.fulfill({ json: { ...view, goals, waiting } }));
      await page.goto(`${f.origin}/agent-company/`);
      await f.whole(page);
      await expect(overlord.locator('[data-next]')).toHaveText('Waiting on You 3');
      await expect(overlord).toContainText('In queue 1');
      await expect(page.locator(`main [data-turn="${t.lag}"]`)).toContainText('Claude worker · in the publication queue · Measure overlord input lag');
      await expect(kit.locator('.state')).toContainText(new RegExp(`^No open goal or work · Accepted ${earlier.work.title} \\S.* · for Find my turn on the phone in ac`));
      await expect(kit.locator('.state time')).toHaveAttribute('datetime', earlier.accepted!.at);
      await expect(kit.locator('.state a').first()).toHaveAttribute('href', new RegExp(`/${earlier.work.task}$`));
      await expect(page.locator('.products')).not.toContainText('Latest');
      await kit.screenshot({ path: info.outputPath(`mixed-${width}.png`) });
      await kit.getByRole('button', { name: 'All 2 accepted here', exact: true }).click();
      for (const item of [earlier, later]) await expect(kit.locator(`[data-accepted] [data-task="${item.work.task}"] a`)).toHaveAttribute('href', new RegExp(`/${item.work.task}$`));
      await expect(kit.locator(`[data-accepted] [data-task="${earlier.work.task}"] time`)).toHaveAttribute('datetime', earlier.accepted!.at);
      await expect(kit.locator(`[data-accepted] [data-task="${earlier.work.task}"]`)).toContainText(/accepted .* by You/);
      await expect(kit.locator(`[data-accepted] [data-task="${later.work.task}"]`)).toContainText('acceptance time not recorded');
      await kit.screenshot({ path: info.outputPath(`mixed-all-${width}.png`) });
      await kit.locator(`[data-accepted] [data-task="${later.work.task}"] a`).click();
      await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText(later.work.title);
      await page.goto(`${f.origin}/agent-company/overlord`);
      await expect(page.getByRole('region', { name: 'Waiting', exact: true })).toContainText('Queue · judge Claude worker · Measure overlord input lag');
      // Without matching assessments, phase still establishes acceptance but cannot establish recency.
      await page.route('**/api/state', route => route.fulfill({ json: { ...view, goals: undate(() => true) } }));
      await page.goto(`${f.origin}/agent-company/`);
      await f.whole(page);
      await expect(kit.locator('.state')).toContainText(/Kit (colours|fonts) · acceptance time not recorded/);
      await expect(overlord.locator('[data-accepted] li')).toHaveCount(2);
      await expect(overlord.locator('[data-accepted]')).toContainText('acceptance time not recorded');
      await expect(page.locator('.products')).not.toContainText('Latest accepted');
      await kit.screenshot({ path: info.outputPath(`undated-${width}.png`) });
      await context.close();
    }
  } finally { await f.close(); }
});

// A document named in a conversation opens in the reader in place: no page load, no wait for the board.
// Resolution only: a board no server can produce today (wiki titles refuse a slash) shows that a path's uniqueness ignores titles.
test('reader addresses keep a verified section and citation, and document paths stay apart from wiki titles', () => {
  const origin = 'http://reader.test', root = '/agent-company/';
  Object.defineProperty(globalThis, 'location', { value: { origin }, configurable: true });
  try {
    const row = (repository: string) => ({ group: 'Documents', repository, title: 'Panes', text: '', board: null, page: null, path: `/${repository}/docs/Panes.md` });
    const repository = (slug: string) => ({ slug, remote: null, actor: 'commander', reason: 'Test', recorded_at: '2026-12-21T00:00:00.000Z', checkout: true, areas: [] });
    const page = { id: 'publish-panes', title: 'docs/Panes.md', path: 'wiki/panes.md', state: 'published', head: true, observation: 'matching', html: null, decisions: [] };
    const board = (slugs: string[], body = '') => ({ actor: 'commander', repositories: slugs.map(repository), links: slugs.map(row), threads: [], comments: [],
      questions: body ? [{ id: 'ask-1', body, current: true }] : [], wiki: { publications: [page] } }) as unknown as Workspace;
    const href = (parts: { link?: { href: string } }[]) => parts.map(part => part.link?.href);
    const file = root + '?read=file&repo=overlord&path=docs%2FPanes.md';

    // A unique checkout path keeps its link next to a wiki of the same name; two checkouts make it ambiguous.
    expect(href(readerLinks(board(['overlord']), root).parts('docs/Panes.md', undefined, true))).toEqual([file]);
    expect(href(readerLinks(board(['overlord', 'ac']), root).parts('docs/Panes.md', undefined, true))).toEqual([undefined]);

    const links = readerLinks(board(['ac']), root);
    const cited = 'https://github.com/spilist/agent-company/blob/main/docs/Development.md#L42';
    const development = root + '?read=file&repo=ac&path=docs%2FDevelopment.md';
    const at = (query: Record<string, string> | string[][]) => origin + root + '?' + new URLSearchParams(query);
    const read = { read: 'file', repo: 'ac', path: 'docs/Development.md' };
    // The cited version stays when it resolves back to this file; another document or site does not ride along.
    expect(links.resolve(at({ ...read, source: cited, section: 'setup' }))?.href).toBe(development + '&source=' + encodeURIComponent(cited) + '&section=setup');
    for (const source of ['https://example.com/x', 'https://github.com/spilist/agent-company/blob/main/docs/Landing.md']) {
      expect(links.resolve(at({ ...read, source }))?.href).toBe(development);
    }
    // One section: the address's own, ahead of a repeated one or a hash.
    expect(links.resolve(at([...Object.entries(read), ['section', 'first'], ['section', 'second']]) + '#third')?.href).toBe(development + '&section=first');
    expect(links.resolve(at(read) + '#third')?.href).toBe(development + '&section=third');

    // A short address in conversation text keeps its whole query; closing punctuation stays outside it.
    for (const [address, expected] of [['?wiki=publish-panes&section=far', root + '?wiki=publish-panes&section=far'],
      ['?read=file&repo=ac&path=docs%2FDevelopment.md&section=setup', development + '&section=setup']]) {
      for (const parts of [links.prose(`(See ${address}).`), links.parts(`(See ${address}).`)]) {
        expect(parts.filter(part => part.link).map(part => [part.title, part.link?.href])).toEqual([[address, expected]]);
      }
    }

    // A decision that cites the wiki at a section still counts as linking to it.
    const wiki = root + '?wiki=publish-panes';
    const cites = readerLinks(board(['ac'], `See ${at({ wiki: 'publish-panes', section: 'far' })}`), root);
    expect(cites.resolve(at({ wiki: 'publish-panes', section: 'far' }))?.href).toBe(wiki + '&section=far');
    expect(cites.backlinks(wiki).map(link => link.href)).toEqual([root + '?read=decision&id=ask-1']);
  } finally { Reflect.deleteProperty(globalThis, 'location'); }
});

for (const width of [390, 1280]) test.describe(`conversation document links at ${width}px`, () => {
  const phone = width === 390;
  test.use({ viewport: { width, height: phone ? 844 : 800 }, hasTouch: phone, isMobile: phone });

  async function conversation(f: Fixture, page: Page) {
    await f.start();
    await f.connect(page);
    const thread = await f.say(page, 'Where is the guide?');
    await f.enroll();
    const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis,
      title: 'Reading guide', markdown: 'Read this guide. See [development](docs/Development.md).', critique: { required: 0, reason: 'Routine fixture', exception: null } });
    const wiki = await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest });
    // A published title inside another site's address is not a mention of that page.
    const architecture = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis,
      title: 'Architecture', markdown: 'How it fits together.', critique: { required: 0, reason: 'Routine fixture', exception: null } });
    await f.apply('fixture-codex', { operation: 'publish', thread, proposal: architecture.key, digest: architecture.result.digest });
    const missing = f.origin + '/agent-company/?read=file&repo=ac&path=docs/Missing.md';
    const said = await f.apply('fixture-codex', { operation: 'comment', thread,
      body: `See docs/Development.md, docs/Architecture.md, ${missing} and the Reading guide. Development stays a word, as does ${thread}. ` +
        'Then docs/Roadmap.md를 읽고 (https://github.com/spilist/agent-company/blob/main/docs/Landing.md). https://example.com/docs/Other.md and https://example.com/Architecture stay text.' });
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const message = pane.locator('.message').filter({ hasText: 'See docs/' });
    await expect(message.getByRole('link', { name: 'Reading guide', exact: true })).toBeVisible();
    return { thread, wiki: wiki.key as string, comment: said.result.comment as string, pane, message, missing };
  }

  test('company conversations link only unique listed paths and repository addresses', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Second checkout' });
      const shared = 'docs/design/qualification/Review Bound.md';
      const other = join(f.directory, 'overlord');
      await mkdir(join(other, 'docs/design/qualification'), { recursive: true });
      await writeFile(join(other, shared), 'Other review rules.');
      await writeFile(join(other, 'docs/Development.md'), 'Other development notes.');
      expect(await readFile(resolve('..', shared), 'utf8')).not.toBe('Other review rules.');
      await f.connect(page);
      const address = f.origin + '/agent-company/?read=file&repo=overlord&path=' + encodeURIComponent(shared);
      const thread = await f.say(page, `See ${shared}, docs/Development.md, docs/Panes.md and ${address}`);
      const message = page.locator('.message').filter({ hasText: shared });
      await expect(message.getByRole('link')).toHaveText(['docs/Panes.md', address]);
      await message.getByRole('link', { name: address }).click();
      await expect(page.getByRole('article', { name: 'Repository document' })).toContainText('Other review rules.');
      await page.goto(`${f.origin}/agent-company/?read=thread&id=${thread}`);
      await expect(page.locator('.reader [data-entry] .prose').filter({ hasText: shared }).getByRole('link')).toHaveText(['docs/Panes.md', address]);
    } finally { await f.close(); }
  });

  test('a reader address opens at its section with its cited version and Back returns to it', async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await f.connect(page);
      const thread = await f.say(page, 'Where are the rules?');
      await f.enroll();
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis,
        title: 'Long guide', markdown: 'Intro.\n\n' + 'Filler paragraph.\n\n'.repeat(80) + '## Far section\n\nThe evidence.', critique: { required: 0, reason: 'Routine fixture', exception: null } });
      const wiki = await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest });
      const cited = 'https://github.com/spilist/agent-company/blob/main/docs/Development.md';
      const reader = f.origin + '/agent-company/?';
      const file = reader + new URLSearchParams({ read: 'file', repo: 'ac', path: 'docs/Development.md', source: cited, section: 'structural-review' });
      const page2 = reader + new URLSearchParams({ wiki: wiki.key, section: 'far-section' });
      const addresses = [file, page2, file.slice(file.indexOf('?')), page2.slice(page2.indexOf('?'))];
      await f.apply('fixture-codex', { operation: 'comment', thread, body: `The rule is at ${file} and the evidence at ${page2} ; in short ${addresses[2]} and ${addresses[3]}.` });
      const message = page.locator('.message').filter({ hasText: 'The rule is at' });
      const links = addresses.map(name => message.getByRole('link', { name, exact: true }));
      const targets = [
        { article: page.getByRole('article', { name: 'Repository document' }), heading: 'Structural review', top: 'Setup' },
        { article: page.getByRole('article', { name: 'Published conclusion' }), heading: 'Far section', top: 'Intro.' },
      ];
      for (const [i, link] of links.entries()) {
        const { article, heading, top } = targets[i % 2];
        await link.click();
        await expect(article.getByRole('heading', { name: heading, exact: true })).toBeInViewport();
        await expect(article.getByText(top, { exact: true })).not.toBeInViewport();
        if (!(i % 2)) await expect(article.getByRole('link', { name: 'Cited version on GitHub ↗' })).toHaveAttribute('href', cited);
        else await expect(page.getByRole('region', { name: 'Linked from' }).getByRole('link', { name: /^Conversation · / })).toHaveCount(1);
        await page.goBack();
        await expect(link).toBeFocused();
        await expect(link).toBeInViewport();
      }
    } finally { await f.close(); }
  });

  test('open, copy, follow and return while the board is held', async ({ page, context }) => {
    const f = new Fixture();
    const board = Promise.withResolvers<void>();
    try {
      await context.grantPermissions(['clipboard-read', 'clipboard-write']);
      const { wiki, comment, message, missing } = await conversation(f, page);
      // Only explicit references are new links: document titles and record IDs stay words.
      // A Korean particle or closing punctuation ends the reference; another site's address stays text.
      await expect(message.getByRole('link')).toHaveText(['docs/Development.md', missing, 'Reading guide', 'docs/Roadmap.md',
        'https://github.com/spilist/agent-company/blob/main/docs/Landing.md']);
      const doc = message.getByRole('link', { name: 'docs/Development.md', exact: true });
      const origin = await page.evaluate(() => performance.timeOrigin);
      let requested = 0;
      await page.route('**/api/state', async route => { requested++; await board.promise; await route.continue(); });

      await doc.click();
      const file = page.getByRole('article', { name: 'Repository document' });
      await expect(file).toContainText('Checkout · ac / docs/Development.md');
      await expect(file.locator('.markdown')).toBeVisible();
      await expect(page.getByRole('navigation', { name: 'Wiki navigation' }).getByRole('button', { name: '← Back' })).toBeVisible();
      await file.getByRole('button', { name: 'Copy Markdown' }).click();
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await readFile(resolve('../docs/Development.md'), 'utf8'));
      await page.goBack();
      await expect(doc).toBeFocused();
      await expect(doc).toBeInViewport();

      // The wiki page, then a document it links, then Back twice and Forward twice.
      await message.getByRole('link', { name: 'Reading guide', exact: true }).click();
      const article = page.getByRole('article', { name: 'Published conclusion' });
      await expect(article).toContainText('Read this guide.');
      await article.getByRole('button', { name: 'Copy Markdown' }).click();
      const published = (await f.state()).wiki.publications.find(p => p.id === wiki)!;
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await readFile(join(f.store, published.path), 'utf8'));
      await article.getByRole('link', { name: 'development' }).click();
      await expect(file).toContainText('Checkout · ac / docs/Development.md');
      await page.goBack();
      await expect(article).toContainText('Read this guide.');
      await page.goBack();
      await expect(message.getByRole('link', { name: 'Reading guide', exact: true })).toBeFocused();
      await page.goForward();
      await expect(article).toContainText('Read this guide.');
      await page.goForward();
      await expect(file).toContainText('Checkout · ac / docs/Development.md');
      await page.goBack();
      await page.goBack();

      // A file that is not there says so in the reader.
      await message.getByRole('link', { name: missing, exact: true }).click();
      await expect(page.getByRole('alert').filter({ hasText: 'Unable to read files' })).toBeVisible();
      await page.goBack();
      await expect(message.getByRole('link', { name: missing, exact: true })).toBeFocused();

      // Everything above happened while every board request was held and without loading the page.
      // Polling may ask meanwhile; none of those requests was answered, so no body waited for one.
      expect(await page.evaluate(() => performance.timeOrigin)).toBe(origin);

      // A correction redraws the message while it is being read; Back finds the same link in it.
      await doc.click();
      await expect(file).toContainText('Checkout · ac / docs/Development.md');
      await f.apply('fixture-codex', { operation: 'amend', thread: (await f.state()).comments.find(c => c.id === comment)!.thread, comment,
        body: 'Read docs/Landing.md first, then docs/Development.md.' });
      board.resolve();
      const amended = page.getByRole('complementary', { name: 'Selected conversation', exact: true }).locator('.message').filter({ hasText: 'Read docs/Landing.md' });
      // The hidden conversation (outside the accessibility tree while reading) is redrawn with the correction before Back.
      await expect(page.locator('.message').filter({ hasText: 'Read docs/Landing.md' })).toHaveCount(1);
      expect(requested).toBeGreaterThan(0);
      await page.goBack();
      await expect(amended.getByRole('link')).toHaveText(['docs/Landing.md', 'docs/Development.md']);
      await expect(amended.getByRole('link', { name: 'docs/Development.md', exact: true })).toBeFocused();
      expect(await page.evaluate(() => performance.timeOrigin)).toBe(origin);
    } finally { board.resolve(); await f.close(); }
  });

  test('leaving before the file arrives and modified clicks leave no reader behind', async ({ page, context }) => {
    const f = new Fixture();
    const read = Promise.withResolvers<void>();
    try {
      const { message } = await conversation(f, page);
      const doc = message.getByRole('link', { name: 'docs/Development.md', exact: true });
      const started = Promise.withResolvers<void>();
      await page.route('**/api/repo-file?**', async route => { started.resolve(); await read.promise; await route.continue().catch(() => {}); });
      const cancelled = page.waitForEvent('requestfailed', request => request.url().includes('/api/repo-file?'));
      await doc.click();
      await started.promise;
      await expect(page.getByRole('article', { name: 'Repository document' })).toContainText('Loading…');
      await page.goBack();
      await expect(doc).toBeFocused();
      // Leaving aborts the read itself.
      await cancelled;
      read.resolve();
      await expect(page.getByRole('article', { name: 'Repository document' })).toHaveCount(0);
      expect(new URL(page.url()).searchParams.has('read')).toBe(false);

      const opened = context.waitForEvent('page');
      await doc.click({ modifiers: ['ControlOrMeta'] });
      await (await opened).close();
      await expect(page.getByRole('article', { name: 'Repository document' })).toHaveCount(0);
      expect(new URL(page.url()).searchParams.has('read')).toBe(false);
    } finally { read.resolve(); await f.close(); }
  });

  test('a conversation about work in another repository opens that checkout, and wiki copy recovers from a failed read', async ({ page, context }) => {
    const f = new Fixture();
    try {
      await context.grantPermissions(['clipboard-read', 'clipboard-write']);
      await f.start();
      await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Second checkout' });
      // Both checkouts hold docs/Development.md; overlord's own copy must open from overlord work.
      const other = 'Overlord development notes.';
      await writeFile(join(f.directory, 'overlord', 'docs', 'Development.md'), other);
      await f.apply('commander', { operation: 'open', title: 'Reach a running worker', body: 'Follow the board link to the terminal.', requirements: 'Show the link.', session: null, consumer: 'fixture-claude' });
      await f.enroll();
      const initial = await f.state();
      const thread = initial.comments[0].thread;
      const mission = initial.goals[0].mission;
      const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, repository: 'overlord', title: 'Open the terminal', requirements: 'Select the right pane.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object;
      const work = (await f.state()).threads.find(t => t.target.kind === 'task' && t.target.id === task)!.id;
      // Its report is also shown in the goal's own conversation, which belongs to ac.
      const expected = async () => (await f.state()).threads.find(t => t.id === work)!.basis.task!.expected;
      const take = await f.apply('fixture-codex', { operation: 'take', task, expected: await expected() });
      const reported = await f.apply('fixture-codex', { operation: 'report', task, expected: await expected(), sortie: take.result.key, summary: 'Reported against docs/Development.md.',
        evidence: [{ reference: 'docs/Development.md:1', observation: 'Read the notes.' }] });
      const reply = (await f.apply('fixture-codex', { operation: 'comment', thread: work, body: 'Reply: docs/Development.md', report: reported.result.key })).result.comment as string;
      await f.apply('fixture-codex', { operation: 'comment', thread: work, body: 'Read docs/Development.md and docs/Panes.md here. Also docs/guides/Setup.md.' });
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread: work, basis: (await f.thread(work)).basis,
        title: 'Terminal guide', markdown: 'Open the pane.', critique: { required: 0, reason: 'Routine fixture', exception: null } });
      const wiki = await f.apply('fixture-codex', { operation: 'publish', thread: work, proposal: proposal.key, digest: proposal.result.digest });
      await f.apply('fixture-codex', { operation: 'comment', thread: work, body: 'Then the Terminal guide.' });
      await f.connect(page);
      await page.goto(`${f.origin}/agent-company/ac/mission:${mission}/${work}`);
      const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
      const file = page.getByRole('article', { name: 'Repository document' });
      const said = pane.locator('.message').filter({ hasText: 'Read docs/Development.md and' });
      await expect(said.getByRole('link', { name: 'docs/guides/Setup.md' })).toHaveAttribute('href', /repo=overlord&path=docs%2Fguides%2FSetup.md/);
      await said.getByRole('link', { name: 'docs/Development.md', exact: true }).click();
      await expect(file).toContainText('Checkout · overlord / docs/Development.md');
      await expect(file).toContainText(other);
      await page.goBack();
      await pane.getByRole('link', { name: 'docs/Panes.md', exact: true }).click();
      await expect(file).toContainText('Checkout · overlord / docs/Panes.md');
      await page.goBack();

      // A report reply corrected while it is read: Back focuses the same link in that reply, never a reused one leading elsewhere.
      await pane.locator('.reply').filter({ hasText: 'Reply: docs/Development.md' }).getByRole('link', { name: 'docs/Development.md', exact: true }).click();
      await expect(file).toContainText('Checkout · overlord / docs/Development.md');
      await f.apply('fixture-codex', { operation: 'amend', thread: work, comment: reply, body: 'Reply: docs/Panes.md, then docs/Development.md' });
      await expect(page.locator('.reply').filter({ hasText: 'docs/Panes.md, then' })).toHaveCount(1);
      await page.goBack();
      await expect(pane.locator('.reply').filter({ hasText: 'docs/Panes.md, then' }).getByRole('link', { name: 'docs/Development.md', exact: true })).toBeFocused();

      // From the goal's conversation, the overlord report's summary and evidence still open overlord's file.
      await page.goto(`${f.origin}/agent-company/ac/mission:${mission}/${thread}`);
      const card = pane.getByRole('article', { name: /^Report: / });
      // The summary and the evidence both name it.
      const named = card.locator('.prose, .evidence').getByRole('link', { name: 'docs/Development.md', exact: true });
      await expect(named).toHaveCount(2);
      for (const index of [0, 1]) {
        await named.nth(index).click();
        await expect(file).toContainText('Checkout · overlord / docs/Development.md');
        await page.goBack();
      }
      // The goal's recent wiki work opens in place too.
      await page.goto(`${f.origin}/agent-company/ac/mission:${mission}`);
      const origin = await page.evaluate(() => performance.timeOrigin);
      await page.locator('.products').getByRole('link', { name: 'Terminal guide', exact: true }).click();
      await expect(page.getByRole('article', { name: 'Published conclusion' })).toContainText('Open the pane.');
      expect(await page.evaluate(() => performance.timeOrigin)).toBe(origin);
      await page.goto(`${f.origin}/agent-company/ac/mission:${mission}/${work}`);

      // The first read of the verified source fails; Copy Markdown reads it again on demand.
      let reads = 0;
      await page.route('**/api/wiki/*', route => ++reads === 1 ? route.fulfill({ status: 503, json: { error: 'unavailable' } }) : route.continue());
      await pane.getByRole('link', { name: 'Terminal guide', exact: true }).click();
      const article = page.getByRole('article', { name: 'Published conclusion' });
      await expect(article).toContainText('Open the pane.');
      await expect.poll(() => reads).toBe(1);
      await article.getByRole('button', { name: 'Copy Markdown' }).click();
      await expect(page.getByRole('status').filter({ hasText: 'Copied' })).toBeVisible();
      const published = (await f.state()).wiki.publications.find(p => p.id === wiki.key)!;
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await readFile(join(f.store, published.path), 'utf8'));
      await page.goBack();

      // A wiki copy still reading when the reader leaves never replaces what was copied afterwards.
      await page.unroute('**/api/wiki/*');
      const late = Promise.withResolvers<void>();
      await page.route('**/api/wiki/*', async route => { await late.promise; await route.continue().catch(() => {}); });
      await pane.getByRole('link', { name: 'Terminal guide', exact: true }).click();
      await article.getByRole('button', { name: 'Copy Markdown' }).click();
      await page.goBack();
      await said.getByRole('link', { name: 'docs/Panes.md', exact: true }).click();
      await file.getByRole('button', { name: 'Copy Markdown' }).click();
      await expect(page.getByRole('status').filter({ hasText: 'Copied' })).toBeVisible();
      const panes = await page.evaluate(() => navigator.clipboard.readText());
      late.resolve();
      await page.waitForTimeout(500);
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(panes);
    } finally { await f.close(); }
  });

  for (const directory of ['docs', 'My Project']) test(`absolute file-viewer references keep their file and line when a wiki has the same name in ${directory}`, async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await f.apply('commander', { operation: 'open', title: 'Keep the file link', body: 'Read the architecture.', requirements: 'Keep the path.', session: null, consumer: 'fixture-claude' });
      await f.enroll();
      const initial = await f.state();
      const thread = initial.comments[0].thread;
      const mission = initial.goals[0].mission;
      const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, repository: 'ac', title: 'Read the path', requirements: 'Keep the complete reference.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object;
      const work = (await f.state()).threads.find(t => t.target.kind === 'task' && t.target.id === task)!.id;
      const expected = async () => (await f.thread(work)).basis.task!.expected;
      const take = await f.apply('fixture-codex', { operation: 'take', task, expected: await expected() });
      const path = `/checkout/${directory}/Architecture.md`;
      const reference = `${path}:12`;
      await f.apply('fixture-codex', { operation: 'report', task, expected: await expected(), sortie: take.result.key, summary: 'Reported against the architecture.', evidence: [{ reference, observation: 'Read the relevant section.' }] });
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread: work, basis: (await f.thread(work)).basis, title: 'Architecture', markdown: 'How it fits together.', critique: { required: 0, reason: 'Routine fixture', exception: null } });
      await f.apply('fixture-codex', { operation: 'publish', thread: work, proposal: proposal.key, digest: proposal.result.digest });
      const document = await f.apply('commander', { operation: 'discuss', target: { kind: 'document', id: 'architecture-rule', reference, version: 'fixture-v1', anchor: null }, body: 'One shared rule.', session: 'fixture-codex' });
      await page.route('**/api/state*', async route => { const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } }); await route.fulfill({ response, json: { ...await response.json(), files: 'https://overlord.test/f/fixture' } }); });
      await f.connect(page);
      const target = `https://overlord.test/f/fixture?file=${encodeURIComponent(path)}&line=12&from=`;
      await page.goto(`${f.origin}/agent-company/ac/mission:${mission}/${work}`);
      const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
      const evidence = pane.locator('.report-card .evidence').filter({ hasText: reference });
      await expect(evidence.getByRole('link', { name: reference, exact: true })).toHaveAttribute('href', new RegExp(`^${target.replace(/[?]/g, '\\?')}`));
      await expect(evidence.getByRole('link', { name: 'Architecture', exact: true })).toHaveCount(0);
      await page.goto(`${f.origin}/agent-company/other/${document.result.thread}`);
      const workLine = pane.locator('.work-line').filter({ hasText: reference });
      await expect(workLine.getByRole('link', { name: reference, exact: true })).toHaveAttribute('href', new RegExp(`^${target.replace(/[?]/g, '\\?')}`));
      await expect(workLine.getByRole('link', { name: 'Architecture', exact: true })).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });
});

test('cancelled work stays with its product when the company and product exchange places', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.apply('commander', { operation: 'repository', slug: 'slides', remote: null, reason: 'Presentation editor' });
    await writeFile(join(f.directory, 'overlord', 'docs', 'Areas.yaml'), 'areas: [');
    await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Unreadable areas' });
    for (const repository of ['slides', 'overlord', 'ac']) {
      const task = (await f.apply('commander', { operation: 'open', title: 'Restore draft', body: 'Restore a draft.', requirements: '1. Keep edits.', session: null, consumer: 'commander', repository })).result.object;
      if (repository === 'ac') continue;
      await f.apply('commander', { operation: 'cancel', task, expected: (await f.thread(task)).basis.task!.expected, reason: 'Deferred.' });
      const goal = (await f.state()).goals.find(g => g.repository === repository)!;
      expect(goal.closed).toBe(false);
      await f.apply('commander', { operation: 'conclude_goal', mission: goal.mission, mission_revision: 1, work_key: goal.work_key!, outcome: 'stopped', reason: 'Deferred.', evidence: [{ reference: 'browser fixture', observation: 'Its only task was cancelled.' }] });
    }
    const mission = (await f.state()).goals.find(g => g.repository === 'slides')!.mission;
    await page.setViewportSize({ width: 390, height: 844 });
    await f.connect(page);
    const malformed = page.getByRole('region', { name: 'overlord repository' });
    await expect(malformed).toContainText('Areas unknown');
    await malformed.locator('summary').click();
    await expect(malformed.locator('[data-history]')).toContainText('Stopped · Areas unknown · 0 accepted · 1 cancelled');
    const slides = page.getByRole('region', { name: 'slides repository' });
    await expect(slides).toContainText('Areas unknown');
    await expect(slides.locator('summary')).toContainText('1 closed goal');
    await slides.getByRole('link', { name: 'slides', exact: true }).click();
    await slides.locator('summary').click();
    const history = slides.locator(`[data-history="${mission}"]`);
    await expect(history).toContainText('Stopped · Areas unknown · 0 accepted · 1 cancelled');
    await expect(page.locator('[data-goal]')).toHaveCount(0);
    await page.getByRole('link', { name: 'Company', exact: true }).click();
    await expect(page.locator('[data-goal]')).toHaveCount(1);
    await expect(page.locator('[data-history]')).toHaveCount(2);
  } finally { await f.close(); }
});
