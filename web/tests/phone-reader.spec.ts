import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('reader history keeps each passage through links, delayed files and browser traversal', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const thread = await f.say(page, 'Collect the operating notes.');
    await f.enroll();
    const publish = async (thread: string, title: string, markdown: string) => {
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: f.thread(thread).basis, title, markdown, critique: { required: 0, reason: 'Routine fixture', exception: null } });
      return (await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest })).key as string;
    };
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Record the alternate route.' })).result.thread;
    const archived = await publish(other, 'Related notes', 'Earlier instructions.');
    await f.apply('fixture-codex', { operation: 'comment', thread: other, body: 'Revise the earlier instructions.' });
    const second = await publish(other, 'Related notes', 'Read the operating notes alongside the decision.');
    const prose = 'A paragraph about the project.\n\n'.repeat(30);
    const id = await publish(thread, 'Operating notes', [
      '## Start', '```mermaid\nflowchart TD\nA --> B\n```', prose, '## Middle', 'See Related notes here.',
      '[prior edition](?wiki=' + archived + ')', 'Core Operating Principles', '`docs/Decisions.md`', '[pinned](https://github.com/spilist/agent-company/blob/abc123/docs/Decisions.md)',
      '[foreign](https://example.com/docs/Decisions.md)', '[missing](docs/Missing.md)', '[explicit](?wiki=' + second + ')',
      '```\nRelated notes\n```', prose
    ].join('\n\n'));
    const root = f.origin + '/agent-company/';
    const back = page.getByRole('button', { name: 'Back', exact: true });
    const forward = page.getByRole('button', { name: 'Forward', exact: true });
    const link = (name: string) => page.getByRole('link', { name, exact: true }).first();
    const passage = link('Related notes');
    const y = () => passage.evaluate(el => el.getBoundingClientRect().top);
    const diagram = page.locator('.wiki-diagram img');
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 844 });
      await page.goto(root + '?wiki=' + id);
      await expect(diagram).toHaveCount(1);
      await expect(passage).toHaveAttribute('href', '/agent-company/?wiki=' + second);
      await expect(link('prior edition')).toHaveAttribute('href', '/agent-company/?wiki=' + archived);
      await expect(page.locator('pre a')).toHaveCount(0);
      await expect(link('foreign')).toHaveAttribute('href', 'https://example.com/docs/Decisions.md');
      await expect(link('explicit')).toHaveAttribute('href', '/agent-company/?wiki=' + second);
      await passage.evaluate(el => el.scrollIntoView({ block: 'center' }));
      const before = await y();
      await passage.click();
      await expect(page).toHaveURL(root + '?wiki=' + second);
      await page.getByRole('region', { name: 'Linked from' }).getByRole('link', { name: 'Operating notes' }).click();
      await expect(diagram).toHaveCount(1);
      await expect(page.locator('h1')).toBeInViewport();
      await page.goBack();
      await expect(page.locator('h1')).toHaveText('Related notes');
      await back.click();
      await expect(diagram).toHaveCount(1);
      await expect.poll(y).toBeCloseTo(before, 0);
      await forward.click();
      await expect(page.locator('h1')).toHaveText('Related notes');
      await page.goForward();
      await expect(page.locator('h1')).toBeInViewport();
      await link('Conversation').click();
      await expect(page.locator('.reader .prose').first()).toHaveText('Collect the operating notes.');
      await back.click();
      await expect(diagram).toHaveCount(1);
      await link('Core Operating Principles').click();
      await expect(page.locator('.markdown')).toContainText('Judge by consumer outcomes');
      await back.click();
      await link('pinned').click();
      await expect(link('Cited version on GitHub ↗')).toHaveAttribute('href', /blob\/abc123\/docs\/Decisions.md/);
      await link('State ownership').click();
      await expect(page.locator('h1')).toHaveText('State Ownership');
      await back.click();
      await expect(link('State ownership')).toBeInViewport();
      await back.click();
      await expect(diagram).toHaveCount(1);
      await link('missing').click();
      await expect(page.getByRole('alert')).toContainText('Unable to read');
      await back.click();
      const pending = Promise.withResolvers<void>();
      const started = Promise.withResolvers<void>();
      await page.route('**/api/repo-file?*', async route => {
        started.resolve();
        await pending.promise;
        await route.fulfill({ json: { text: 'Late result' } });
      }, { times: 1 });
      await link('docs/Decisions.md').click();
      await started.promise;
      await back.click();
      pending.resolve();
      await expect(diagram).toHaveCount(1);
      await expect(page.locator('h1')).toHaveText('Operating notes');
      await expect(page.locator('.reader')).not.toContainText('Late result');
      expect(await page.evaluate(() => document.querySelector('main')!.scrollWidth)).toBe(width);
    }
    const snapshot = f.show();
    const article = snapshot.wiki.publications.find(p => p.id === second)!;
    snapshot.wiki.publications.push({ ...article, title: 'Core Operating Principles', id: 'conflict' });
    await page.route('**/api/state', route => route.fulfill({ json: snapshot }));
    await page.goto(root + '?wiki=' + id);
    await expect(page.getByText('Core Operating Principles', { exact: true })).toBeVisible();
    await expect(link('Core Operating Principles')).toHaveCount(0);
    await expect(link('docs/Decisions.md')).toBeVisible();
  } finally { await f.close(); }
});

test('an interrupted return keeps the last readable passage and nested section', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const thread = await f.say(page, 'Related notes and Core Operating Principles');
    await f.enroll();
    const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: f.thread(thread).basis,
      title: 'Related notes', markdown: '`web/Workspace.md` and `.private/Secret.md` and `docs/Decisions.md`',
      critique: { required: 0, reason: 'Routine fixture', exception: null } });
    const id = (await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest })).key;
    const state = f.show();
    const article = state.wiki.publications[0];
    state.wiki.publications.push({ ...article, head: false, id: 'archived' }, { ...article, id: 'conflict', title: 'Core Operating Principles' });
    await page.route('**/api/state', route => route.fulfill({ json: state }));
    const root = f.origin + '/agent-company/';
    await page.goto(root + '?wiki=' + id);
    const link = (name: string) => page.getByRole('link', { name, exact: true }).first();
    await link('docs/Decisions.md').waitFor();
    expect.soft(await link('web/Workspace.md').count()).toBe(1);
    expect.soft(await link('.private/Secret.md').count()).toBe(0);
    expect.soft(await page.locator('.incoming a').count()).toBe(1);
    await link('Conversation').click();
    await page.locator('.prose').first().waitFor();
    expect.soft(await link('Related notes').count()).toBe(1);
    expect.soft(await link('Core Operating Principles').count()).toBe(0);
    await page.goBack();
    await link('docs/Decisions.md').click();
    const nested = link('State ownership');
    await nested.evaluate(el => { el.scrollIntoView({ block: 'start' }); el.closest('main')!.scrollTop -= 130; });
    const y = await nested.evaluate(el => el.getBoundingClientRect().top);
    await nested.click();
    await link('intake review').click();
    const heading = page.getByRole('heading', { name: 'Conversation intake', exact: true });
    await heading.waitFor();
    await expect.soft(heading).toBeInViewport({ timeout: 1000 });
    await page.goBack();
    await link('intake review').waitFor();
    const pending = Promise.withResolvers<void>();
    await page.route('**/api/repo-file?*', async route => {
      await pending.promise;
      await route.fulfill({ status: 404 });
    }, { times: 1 });
    await page.goBack();
    await page.getByText('Loading…', { exact: true }).waitFor();
    await page.goBack();
    await link('docs/Decisions.md').waitFor();
    pending.resolve();
    await page.goForward();
    await nested.waitFor();
    await expect.poll(() => nested.evaluate(el => el.getBoundingClientRect().top), { timeout: 1500 }).toBeCloseTo(y, 0);
  } finally { await f.close(); }
});
