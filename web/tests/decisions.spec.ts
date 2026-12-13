import { test, expect, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

const SIZES = [[390, 664], [1280, 800]] as const;
const LONG = 'Delete_at_once_without_keeping_anything_at_all_even_when_a_failure_was_reported_in_between_runs';
const region = (page: Page) => page.getByRole('region', { name: 'Decisions waiting for you', exact: true });
const cards = (page: Page) => region(page).locator('[data-decision]');
const overflow = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);

test('level 0 starts with the decisions waiting for the commander, answers and refusals stay in the full view', async ({ page, browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const touch = await phone.newPage();
  await touch.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const ask = async (thread: string, body: string, options: string[], respondent = 'commander', grounds?: string) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body, options, respondent, grounds, affects: [], supersedes: null })).key as string;
  async function shots(name: string, count: number) {
    for (const view of [page, touch]) await expect(cards(view)).toHaveCount(count);
    for (const [width, height] of SIZES) {
      await page.setViewportSize({ width, height }); await page.evaluate(() => scrollTo(0, 0));
      expect(await overflow(page)).toBe(0);
      await page.screenshot({ path: info.outputPath(`decisions-${name}-${width}x${height}.png`) });
    }
    expect(await overflow(touch)).toBe(0);
    await touch.evaluate(() => scrollTo(0, 0)); await touch.screenshot({ path: info.outputPath(`decisions-${name}-390x844-touch.png`) });
  }
  try {
    await f.start(); await f.connect(page);
    const first = await f.say(page, 'Make first use work without my help.');
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await f.connect(touch);
    await f.enroll(); await f.frame(first);
    const source = f.show().comments[0].source;
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: f.thread(first).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request' });
    const task = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: f.thread(first).basis, mission: goal.result.object, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
    await page.goto(`${f.origin}/agent-company/`);
    await expect(region(page)).toContainText('No decision is waiting for you.');
    await expect(page).toHaveTitle('Agent Company');
    expect((await region(page).boundingBox())!.height).toBeLessThan(60);
    await expect(page.locator('main').getByRole('region', { name: 'Decisions waiting for you', exact: true })).toBeVisible();
    await expect(page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('region', { name: 'Decisions waiting for you', exact: true })).toHaveCount(0);
    await expect(page.getByRole('button', { name: /Needs me/ })).toHaveCount(0);
    await shots('none', 0);

    const one = await ask(first, 'Which scope is reserved for this observation?', ['Installation only', 'Whole first use']);
    const card = cards(page).first();
    await expect(card.getByText('Which scope is reserved for this observation?', { exact: true })).toBeVisible();
    await expect(card.locator('time')).toHaveText(/^Waiting \d+m$/);
    await expect(card.getByText('Board Main')).toBeVisible();
    await expect(card.locator('a.grounds')).toHaveAttribute('href', `/agent-company/other/${first}?decision=${one}`);
    await expect(card.locator('textarea, button')).toHaveCount(0);
    await expect(region(page)).not.toContainText('waiting for you');
    await expect(page).toHaveTitle('(1) Agent Company');
    await expect(region(page).locator('.head')).toContainText('1 waiting');
    await expect(page.getByRole('toolbar', { name: 'Views' })).not.toContainText('1');
    await shots('one', 1);

    const two = await ask(task, '릴리스 노트에 내부 리팩터링도 적습니까, 아니면 사용자가 보는 변화만 적습니까?', []);
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Keep the installer log?', session: 'fixture-codex' })).result.thread as string;
    const three = await ask(other, 'Keep the installer log after a successful run?', ['Keep for a week', 'Keep the last three', LONG]);
    const elsewhere = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'A matter for the other session', session: 'fixture-codex' })).result.thread as string;
    await ask(elsewhere, 'A question for another respondent', ['Yes', 'No'], 'fixture-claude');
    const judged = (await f.apply('fixture-codex', { operation: 'open', title: 'Human review result', body: 'Deliver the human review result', requirements: 'Inspect the actual result.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
    const take = await f.apply('fixture-codex', { operation: 'take', task: judged, expected: f.thread(judged).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: judged, expected: f.thread(judged).basis.task!.expected, sortie: take.result.key, summary: 'Ready for the commander.', evidence: [{ reference: 'browser fixture', observation: 'Delivered result awaiting assessment.' }] });
    expect(f.show().decisions!).toEqual([{ question: one, thread: first, goal: null, repository: null }, { question: two, thread: task, goal: goal.result.object, repository: 'ac' }, { question: three, thread: other, goal: null, repository: null }]);
    await expect(cards(page)).toHaveCount(3);
    expect(await cards(page).evaluateAll(all => all.map(card => card.getAttribute('data-decision')))).toEqual([one, two, three]);
    const written = region(page).locator(`[data-decision="${two}"]`);
    await expect(written.getByText('Goal First use works')).toBeVisible();
    await expect(written.getByText('Repository ac')).toBeVisible();
    await expect(cards(page).locator('button, textarea, input')).toHaveCount(0);
    await expect(written.getByRole('link', { name: 'Open decision', exact: true })).toHaveAttribute('href', `/agent-company/ac/mission:${goal.result.object}/${task}?decision=${two}`);
    await expect(region(page).getByText('A question for another respondent')).toHaveCount(0);
    const also = region(page).locator('[data-also]');
    await expect(also).toHaveAttribute('data-also', judged);
    await expect(also).toContainText('Your assessment');
    await expect(page).toHaveTitle('(4) Agent Company');
    await expect(region(page)).not.toContainText('waiting for you');
    await shots('several', 3);

    const areas = await region(touch).locator('button, a').evaluateAll(all => all.map(control => { const r = control.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; }));
    expect(Math.min(...areas.map(([, top, , bottom]) => bottom - top))).toBeGreaterThanOrEqual(44);
    const overlaps = areas.flatMap((a, i) => areas.slice(i + 1).filter(b => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]));
    expect(overlaps).toEqual([]);
    const log = cards(touch).filter({ hasText: 'Keep the installer log after a successful run?' });
    await log.getByRole('link', { name: 'Open decision', exact: true }).tap();
    const full = touch.locator(`[data-decision-target="${three}"]`);
    await expect(full.getByRole('button', { name: LONG })).toBeVisible();
    expect(await overflow(touch)).toBe(0);
    await full.getByRole('button', { name: 'Keep the last three', exact: true }).tap();
    await expect(log).toHaveCount(0);
    await touch.getByRole('button', { name: 'Close conversation', exact: true }).tap();
    await expect(cards(page).filter({ hasText: 'Keep the installer log after a successful run?' })).toHaveCount(0);
    const answered = f.show();
    const answer = answered.comments.find(c => c.id === answered.questions.find(q => q.id === three)!.answer)!;
    expect([answer.thread, answer.actor, answer.body]).toEqual([other, 'commander', 'Keep the last three']);

    await written.getByRole('link', { name: 'First use works', exact: true }).click();
    await expect(page).toHaveURL(new RegExp(`/agent-company/ac/mission:${goal.result.object}$`));
    await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();

    const secondTask = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: f.thread(first).basis, mission: goal.result.object, mission_revision: 1, title: 'Second observation', requirements: 'Another caller to retain.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
    const body = 'Should the release note include the refactor?\n' + 'A long explanation of the proposed change.\n'.repeat(20) + 'End of question.';
    const four = await ask(secondTask, body, ['Installation only', 'Whole first use'], 'commander', 'Read the release notes.');
    await f.apply('fixture-codex', { operation: 'comment', thread: secondTask, body: 'Follow-up details. '.repeat(120) });
    await expect(cards(page)).toHaveCount(3);
    for (const view of [touch, page]) {
      const item = region(view).locator(`[data-decision="${four}"]`);
      await expect(item).toBeVisible();
      const lines = await item.locator('.ask').evaluate(el => el.clientHeight / parseFloat(getComputedStyle(el).lineHeight));
      expect(lines).toBeCloseTo(3, 1);
      await expect(item).not.toContainText('Read the release notes.');
      await expect(item.locator('a[href*="?decision="]')).toHaveCount(1);
      await expect(item.locator('button, textarea')).toHaveCount(0);
      await view.evaluate(thread => localStorage.setItem(`ac.thread.mode.${thread}`, 'knowledge'), secondTask);
      const read = item.getByRole('link', { name: 'Read grounds', exact: true });
      await expect(read).toHaveAccessibleDescription(body.split('\n')[0]);
      if (view === touch) await read.tap(); else await read.press('Enter');
      const message = view.locator(`[data-decision-target="${four}"]`);
      await expect(message).toBeFocused();
      await expect(message).toContainText('End of question.');
      await expect(message.locator('.grounds-html')).toHaveText('Read the release notes.');
      await expect.poll(() => message.evaluate(el => {
        const pane = el.closest('.pane-body')!.getBoundingClientRect();
        const top = el.querySelector('.prose')!.getBoundingClientRect().top;
        return top >= pane.top && top + 24 < pane.bottom;
      })).toBe(true);
    }
    await touch.getByRole('button', { name: 'Close conversation', exact: true }).tap();
    const detail = page.locator(`[data-decision-target="${four}"]`);
    const choice = detail.getByRole('button', { name: 'Installation only', exact: true });
    let held = false;
    await page.route('**/api/commands', async route => { held = await choice.isDisabled(); await f.apply('fixture-codex', { operation: 'revise', task: secondTask, expected: f.thread(secondTask).basis.task!.expected, title: 'Second observation', requirements: 'Changed criteria after the question.', consumer: 'fixture-claude', reason: 'The requirements changed.' }); await route.continue(); }, { times: 1 });
    await choice.click();
    await expect(detail.getByRole('status')).toContainText('must be asked again');
    expect(held).toBe(true);
    await expect(cards(page)).toHaveCount(2);
    expect(f.show().questions.find(q => q.id === four)!.answer).toBeNull();
    await expect(detail.getByRole('button', { name: 'Installation only' })).toHaveCount(0);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await cards(page).first().getByRole('link', { name: 'Open decision' }).click();
    await page.locator(`[data-decision-target="${one}"]`).getByRole('button', { name: 'Installation only', exact: true }).click();
    await expect(cards(page)).toHaveCount(1);

    await region(touch).locator(`[data-decision="${two}"]`).getByRole('link', { name: 'Open decision', exact: true }).tap();
    const pane = touch.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await touch.setViewportSize({ width: 390, height: 664 });
    await pane.getByLabel('Your answer', { exact: true }).tap();
    const keyboard = touch.getByRole('group', { name: 'Virtual keyboard' });
    expect(await keyboard.evaluate(el => el.dispatchEvent(new Event('contextmenu', { bubbles: true, cancelable: true })))).toBe(false);
    await keyboard.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    await keyboard.getByRole('button', { name: 'ㅏ', exact: true }).tap();
    await expect(pane.getByLabel('Your answer', { exact: true })).toHaveValue('하');
    await expect(pane.getByLabel('Answer composing')).toHaveCount(0);
    expect(await pane.getByLabel('Your answer', { exact: true }).evaluate(el => { const r = el.getBoundingClientRect(); return document.elementFromPoint(r.left + r.width / 2, r.top + 2) === el && document.elementFromPoint(r.left + r.width / 2, r.bottom - 2) === el; })).toBe(true);
    expect(await pane.getByRole('button', { name: 'Send answer ↗', exact: true }).evaluate(el => { const r = el.getBoundingClientRect(); return document.elementFromPoint(r.left + r.width / 2, r.top + 2) === el && document.elementFromPoint(r.left + r.width / 2, r.bottom - 2) === el; })).toBe(true);
    await touch.screenshot({ path: info.outputPath('answer-keyboard-390x664.png') });
    await pane.getByRole('button', { name: 'Send answer ↗', exact: true }).tap();
    await expect(cards(page)).toHaveCount(0);
    expect([f.show().comments.at(-1)!.thread, f.show().comments.at(-1)!.body]).toEqual([task, '하']);
    expect(await touch.evaluate(id => localStorage.getItem(`ac.answer.${id}`), two)).toBe('');
    await expect(region(page)).toContainText('No decision is waiting for you.');
    // A stale todo belongs to main, who re-asks: the commander sees no stale line.
    await expect(also).toHaveCount(1);
    await expect(also.filter({ hasText: 'Question must be asked again' })).toHaveCount(0);
    await expect(page).toHaveTitle('(1) Agent Company');
  } finally { await phone.close(); await f.close(); }
});

test('the specimen page shows the decision section with one, several and no decisions', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await f.start();
    for (const [width, height] of [[390, 844], [1280, 800]]) {
      await page.setViewportSize({ width, height });
      await page.goto(`${f.origin}/agent-company/design/?only=decisions&capture=1`);
      const specimen = (name: string) => page.locator(`[data-specimen="${name}"]`);
      await expect(specimen('one').locator('[data-decision]')).toHaveCount(1);
      await expect(specimen('one').locator('time')).toHaveText('Waiting 2d 3h');
      await expect(specimen('several').locator('[data-decision]')).toHaveCount(3);
      await expect(specimen('several').locator('time').last()).toHaveText('Waiting 12m');
      await expect(specimen('several').locator('[data-also]')).toHaveText(/Your assessment/);
      await expect(specimen('none')).toContainText('No decision is waiting for you.');
      const owed = specimen('owed').getByRole('region', { name: 'Messages waiting for a reply' });
      await expect(owed).toContainText('Check the release notes before Friday.');
      await expect(owed).toContainText('owner on atlas');
      await expect(owed.locator('[data-owed]')).toHaveAttribute('href', '/agent-company/ac/mission:atlas-goal/atlas-aged');
      await expect(specimen('none').getByRole('region', { name: 'Messages waiting for a reply' })).toHaveCount(0);
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      await page.screenshot({ path: info.outputPath(`atlas-decisions-${width}.png`), fullPage: true });
    }
  } finally { await f.close(); }
});

test('a decision, a page name and a source question lead to the exact publication or conversation', async ({ page, browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Record the installation plan.');
    await f.enroll();
    const ask = (target: string, ...args: string[]) => execFileSync('../target/debug/ac', ['workspace', 'ask', target, 'Proceed?', ...args], {
      env: { ...process.env, AC_WORKSPACE_ENDPOINT: f.origin + '/agent-company', AC_SESSION_CREDENTIAL: join(f.store, 'credentials/fixture-codex.key') },
    });
    const answer = async (body: string) => {
      const question = f.show().questions.at(-1)!;
      await f.apply('commander', { operation: 'answer', thread, question: question.id, basis: question.response_basis, body });
      return question.id;
    };
    ask(thread);
    const source = await answer('Only after a trial.');
    const title = '설치 계획 (v1.2+)';
    const publish = async (markdown: string) => {
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: f.thread(thread).basis, title, markdown, critique: { required: 0, reason: 'Routine fixture', exception: null } });
      return (await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest })).key as string;
    };
    const id = await publish('Reviewed instructions.\n\n' + 'Read this step.\n\n'.repeat(60));
    ask(thread);
    await answer('A later answer.');
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Read this first.' })).result.thread;
    await f.apply('fixture-codex', { operation: 'comment', thread: other, body: `See 「${title}」 today.` });
    ask(other, '--grounds', `Read 「${title}」 first.`);
    const root = f.origin + '/agent-company/';
    const url = root + '?wiki=' + id;
    const original = f.show().wiki.publications.find(p => p.id === id)!;
    const published = await readFile(join(f.store, original.path), 'utf8');
    const card = page.locator('[data-decision]');
    const link = card.getByRole('link', { name: 'Wiki · ' + title });
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 844 });
      await page.goto(root);
      await link.click();
      await expect(page).toHaveURL(url);
      await page.reload();
      const article = page.getByRole('article', { name: 'Published conclusion' });
      await expect(article.getByRole('heading', { name: title })).toBeVisible();
      await expect(article).toContainText('Reviewed instructions.');
      const measure = (await article.boundingBox())!.width;
      expect(measure).toBeGreaterThan(width === 390 ? 330 : 600);
      expect(measure).toBeLessThanOrEqual(760);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
      await expect(article.getByText('Only after a trial.')).toHaveCount(1);
      await expect(article).not.toContainText('A later answer.');
      const download = article.getByRole('button', { name: 'Download Markdown ↗' });
      await download.scrollIntoViewIfNeeded();
      await expect(download).toBeInViewport();
      const [file] = await Promise.all([page.waitForEvent('download'), download.click()]);
      expect(await readFile(await file.path(), 'utf8')).toBe(published);
      await page.goBack();
      await f.whole(page);
      await card.getByRole('link', { name: 'Read grounds' }).click();
      await expect(page.locator('.message .prose a')).toHaveAttribute('href', '/agent-company/?wiki=' + id);
      await page.locator('.question').getByRole('link', { name: 'Wiki · ' + title }).click();
      await expect(page).toHaveURL(url);
      await article.getByRole('link', { name: 'Proceed?' }).click();
      await expect(page.locator(`[data-decision-target="${source}"]`)).toBeInViewport();
    }
    const fresh = await browser.newPage();
    await fresh.goto(url);
    await fresh.getByLabel('Access key', { exact: true }).fill(f.token);
    await fresh.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(fresh.locator('h1')).toHaveText(title);
    await fresh.close();

    const conflict = f.show();
    conflict.questions.at(-1)!.about = { kind: 'wiki', id: 'unavailable' };
    await page.route('**/api/state', route => route.fulfill({ json: conflict }));
    await page.goto(root);
    await expect(card).toContainText('Decision subject unavailable');
    await expect(link).toHaveCount(0);
    await page.unroute('**/api/state');

    const latest = await publish('<!-- The answers are the whole conclusion. -->');
    await page.goto(root);
    await expect(card).toContainText('Proceed?');
    await expect(link).toHaveCount(0);
    await page.getByRole('button', { name: 'Links', exact: true }).click();
    await page.getByRole('region', { name: 'Links' }).getByRole('link', { name: title, exact: true }).click();
    await expect(page).toHaveURL(root + '?wiki=' + latest);
    await expect(page.locator('.publication')).toContainText('A later answer.');
    await expect(page.locator('.publication')).not.toContainText('no longer matches');
    ask(other, '--about', 'wiki:' + id);
    await page.goto(root);
    await link.click();
    await expect(page.locator('.publication')).toContainText('Reviewed instructions.');
    await expect(page.locator('.publication')).not.toContainText('A later answer.');
    await page.evaluate(id => localStorage.setItem('ac.thread.mode.' + id, 'knowledge'), thread);
    ask(other, '--about', 'thread:' + thread);
    await page.goto(root);
    await card.getByRole('link', { name: /Conversation ·/ }).click();
    await expect(page.getByRole('region', { name: 'Conversation', exact: true })).toBeVisible();
    const snapshot = f.show();
    snapshot.wiki.publications.find(p => p.id === id)!.state = 'pending';
    await page.route('**/api/state', route => route.fulfill({ json: snapshot }));
    await page.goto(url);
    await expect(page.getByText('Published page not found.')).toBeVisible();
    await page.unroute('**/api/state');
    await writeFile(join(f.store, original.path), 'Changed content');
    await page.goto(url);
    await expect(page.locator('.publication')).toContainText('The file no longer matches');
    await expect(page.locator('.publication')).not.toContainText('Changed content');
    await page.goto(root + '?wiki=missing');
    await expect(page.getByText('Published page not found.')).toBeVisible();
  } finally { await f.close(); }
});
