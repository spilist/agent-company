import { test, expect, type Page, type Request } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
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
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: f.thread(first).basis, mission: null, mission_revision: null, title: 'Original installation mission', intent: 'Own installation failures.', source, reason: 'Interpret the original request' });
    await f.apply('commander', { operation: 'place_goal', mission: goal.result.object, area: 'board', previous: null, reason: 'Short navigation label.', mission_revision: 1, display_title: 'First use works' });
    const task = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: f.thread(first).basis, mission: goal.result.object, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
    await page.goto(`${f.origin}/agent-company/`);
    await expect(region(page)).toContainText('No decision is waiting for you.');
    await expect(page).toHaveTitle('Agent Company');
    expect((await region(page).boundingBox())!.height).toBeLessThan(60);
    await expect(page.locator('main').getByRole('region', { name: 'Decisions waiting for you', exact: true })).toBeVisible();
    await expect(page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('region', { name: 'Decisions waiting for you', exact: true })).toHaveCount(0);
    await expect(page.getByRole('button', { name: /Needs me/ })).toHaveCount(0);
    await expect(page.locator(`[data-goal="${goal.result.object}"] .goal-head a`).first()).toHaveText('First use works');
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

const GROUNDS = 'The installer failed twice on a clean phone.\n\nThe last sentence of the grounds is here.';
const BODY = 'Which scope is reserved for this observation?\nThe second line of the question stays readable.\nA third line.\nThe last line of the question body.';

/** Every state read of a page, with the view it asked for and what crossed the wire. */
function record(page: Page) {
  const reads: { view: string; status: number; bytes: number }[] = [];
  page.on('requestfinished', async (request: Request) => {
    if (!request.url().endsWith('/api/state')) return;
    const response = await request.response();
    const sizes = await request.sizes();
    reads.push({ view: request.headers()['ac-view'] ?? 'full', status: response?.status() ?? 0, bytes: sizes.responseBodySize + sizes.responseHeadersSize });
  });
  return reads;
}

async function login(page: Page, f: Fixture, token = f.token) {
  await page.goto(`${f.origin}/agent-company/`);
  await page.getByLabel('Access key', { exact: true }).fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
}

test('a phone first reads only its decisions and boards, and the rest when it is asked for', async ({ page, browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Make first use work without my help.');
    await f.enroll(); await f.frame(thread);
    const source = f.show().comments[0].source;
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread, basis: f.thread(thread).basis, mission: null, mission_revision: null, title: 'Original installation mission', intent: 'Own installation failures.', source, reason: 'Interpret the original request' });
    await f.apply('commander', { operation: 'place_goal', mission: goal.result.object, area: 'board', previous: null, reason: 'Short navigation label.', mission_revision: 1, display_title: 'First use works' });
    await f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission: goal.result.object, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' });
    const id = (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: BODY, options: ['Installation only', 'Whole first use'], respondent: 'commander', grounds: GROUNDS, affects: [], supersedes: null })).key as string;

    const touch = await phone.newPage();
    const reads = record(touch);
    await login(touch, f);
    const decisions = touch.getByRole('region', { name: 'Decisions waiting for you', exact: true });
    const card = decisions.locator(`[data-decision="${id}"]`);
    await expect(card).toBeVisible();
    await expect(touch.getByRole('status').filter({ hasText: 'Only decisions and boards are loaded.' })).toBeVisible();
    // Nothing is drawn as if it were the whole board: no goals, no new request, no conversations.
    for (const name of ['Everything else whiteboard', 'Goals']) await expect(touch.getByRole('region', { name, exact: true })).toHaveCount(0);
    await expect(touch.getByRole('form', { name: 'New request composer', exact: true })).toHaveCount(0);
    // The way past the decisions to the goals is offered without reading anything more.
    await expect(decisions.getByRole('button', { name: 'Go to goals', exact: true })).toBeVisible();
    await expect(touch).toHaveTitle('(1) Agent Company');
    await touch.screenshot({ path: info.outputPath('first-390x844.png') });

    await card.getByRole('link', { name: 'Read grounds' }).tap();
    await expect(card.getByText('The last line of the question body.')).toBeVisible();
    await expect(card.getByText('The last sentence of the grounds is here.')).toBeVisible();
    await expect(card.getByRole('list', { name: 'Choices' })).toContainText('Whole first use');
    await expect(card.locator('textarea')).toHaveCount(0);
    await touch.screenshot({ path: info.outputPath('first-grounds-390x844.png'), fullPage: true });

    await touch.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    const menu = touch.getByRole('navigation', { name: 'Whiteboards', exact: true });
    await expect(menu.getByRole('link', { name: 'First use works' })).toBeVisible();
    await expect(menu.getByRole('link', { name: 'Everything else' })).toBeVisible();
    await touch.screenshot({ path: info.outputPath('first-menu-390x844.png') });
    // Wait out at least one poll: a poll asks for the first view again and an unchanged one costs only its headers.
    await touch.waitForTimeout(3500);
    await touch.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await expect.poll(() => reads.length).toBeGreaterThan(1);
    expect(reads.every(read => read.view === 'first'), JSON.stringify(reads)).toBe(true);
    expect(reads[0].status).toBe(200);
    const cumulative = reads.reduce((sum, read) => sum + read.bytes, 0);
    info.attachments.push({ name: 'first-reads.json', contentType: 'application/json', body: Buffer.from(JSON.stringify({ reads, cumulative })) });
    expect(cumulative).toBeLessThan(23000);

    // Answering opens the conversation on the full board, at the decision, with the answer form.
    await card.getByRole('button', { name: 'Answer in the conversation ↗', exact: true }).tap();
    const pane = touch.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await expect(pane.getByRole('button', { name: 'Whole first use', exact: true })).toBeVisible();
    await expect(pane.getByRole('textbox').first()).toBeVisible();
    expect(reads.filter(read => read.view === 'board')).toHaveLength(1);
    expect(reads.at(-1)!.view).toBe('board');

    // A link that names a place reads the full board as before.
    reads.length = 0;
    await touch.goto(`${f.origin}/agent-company/other/${thread}?decision=${id}`);
    await expect(pane.getByRole('button', { name: 'Whole first use', exact: true })).toBeVisible();
    expect(reads.map(read => read.view)).toEqual(['board']);

    // A written draft keeps the full board from the start of the next visit; the first view is never drawn.
    await f.keep('commander', '0f8fad5b-d9cb-469f-a165-70867728950e', 0, { operation: 'comment', thread, body: 'Not sent yet' });
    reads.length = 0;
    await touch.goto(`${f.origin}/agent-company/`);
    await expect(touch.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expect(touch.getByRole('status').filter({ hasText: 'Only decisions and boards are loaded.' })).toHaveCount(0);
    expect(reads.map(read => read.view)).toEqual(['first', 'board']);
  } finally { await phone.close(); await f.close(); }
});

// Where the goals start on the board, against the top of the screen.
const goalsTop = (page: Page) => page.locator('main').getByRole('region', { name: 'Goals', exact: true }).evaluate(el => el.getBoundingClientRect().top);
const focused = (page: Page) => page.evaluate(() => document.activeElement?.getAttribute('aria-label') ?? document.activeElement?.tagName);
const stageTop = (page: Page) => page.locator('main.workspace').evaluate(el => el.scrollTop);

test('one tap past a long list of decisions reaches the goals from the phone first read and on the desktop board', async ({ browser }, info) => {
  test.setTimeout(180000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const desk = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  try {
    await f.start();
    const setup = await desk.newPage();
    await f.connect(setup);
    const thread = await f.say(setup, 'Make first use work without my help.');
    await f.enroll();
    const source = f.show().comments[0].source;
    const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: f.thread(thread).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object as string;
    await f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission: goal, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: null });
    // Ten decisions, each on its own conversation, make the list longer than any first screen.
    for (let n = 1; n <= 10; n++) {
      const own = (await f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission: goal, mission_revision: 1, title: `Choice ${n}`, requirements: 'Inspect the board.', consumer: 'commander', session: null })).result.object as string;
      await f.apply('fixture-codex', { operation: 'question', thread: own, basis: f.thread(own).basis, body: `Decision ${n}: which of the two installation paths should the company keep once the failed caller is retained and the cause is named?`, options: ['Keep the first', 'Keep the second'], respondent: 'commander', affects: [], supersedes: null });
    }

    // Without the tap the board opens at its top, decisions first, and the goals are below the first screen.
    const plain = await phone.newPage();
    await login(plain, f);
    await expect(cards(plain)).toHaveCount(10);
    await f.whole(plain);
    await expect(plain.locator('main').getByRole('region', { name: 'Goals', exact: true })).toBeAttached();
    expect(await goalsTop(plain), 'the goals start below the first screen of a phone').toBeGreaterThanOrEqual(844);
    expect(await stageTop(plain)).toBe(0);
    await plain.close();

    // From the first read one tap reads the full board once, even when tapped again while it loads.
    const touch = await phone.newPage();
    const views: string[] = [];
    let hold: () => void = () => {};
    const held = new Promise<void>(resolve => { hold = resolve; });
    await touch.route('**/api/state', async route => {
      // A poll of a board already read carries its tag; only an untagged board read is a new full read.
      const view = (route.request().headers()['ac-view'] ?? '') + (route.request().headers()['if-none-match'] ? '+tag' : '');
      views.push(view);
      if (view === 'board') await held;
      await route.continue();
    });
    await login(touch, f);
    await expect(cards(touch)).toHaveCount(10);
    const jump = region(touch).getByRole('button', { name: 'Go to goals', exact: true });
    await expect(jump).toBeInViewport();
    expect(views.every(view => view === 'first'), views.join(',')).toBe(true);
    await touch.screenshot({ path: info.outputPath('goals-jump-first-390x844.png') });
    await jump.tap();
    await expect(touch.getByRole('status').filter({ hasText: 'Loading the full board…' })).toBeVisible();
    await jump.tap();
    await expect.poll(() => views.filter(view => view === 'board').length).toBe(1);
    hold();
    const goals = touch.locator('main').getByRole('region', { name: 'Goals', exact: true });
    await expect(goals).toBeVisible();
    expect(views.filter(view => view === 'board'), 'one full read for two taps').toHaveLength(1);
    await expect.poll(() => focused(touch)).toBe('Goals');
    expect(views.filter(view => view === 'board'), 'still one full read once the move is done').toHaveLength(1);
    // What was below the first screen is now wholly on it: the heading and the goal's own link.
    await expect(goals.getByText('Goals', { exact: true }), 'the Goals heading is wholly on the phone screen').toBeInViewport({ ratio: 1 });
    await expect(goals.getByRole('link', { name: 'First use works' }), 'the first goal link is wholly on the phone screen').toBeInViewport({ ratio: 1 });
    await touch.screenshot({ path: info.outputPath('goals-jump-after-390x844.png') });
    // The decisions and the new request are still on the board above, as before.
    await expect(cards(touch)).toHaveCount(10);
    await expect(touch.getByRole('form', { name: 'New request composer', exact: true })).toBeAttached();
    await touch.close();

    // A read that fails drops the move: when a later poll brings the board, it stays at its top.
    const failing = await phone.newPage();
    // The first board read fails; the next waits until the failure has been seen on screen.
    let refused = 0, retry: () => void = () => {};
    const retried = new Promise<void>(resolve => { retry = resolve; });
    await failing.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] !== 'board') return route.continue();
      if (refused++ === 0) return route.fulfill({ status: 503, contentType: 'application/json', body: '{}' });
      await retried; await route.continue();
    });
    await login(failing, f);
    await region(failing).getByRole('button', { name: 'Go to goals', exact: true }).tap();
    await expect(failing.getByRole('status').filter({ hasText: 'The full board could not be read: Workspace unavailable (503).' })).toBeVisible();
    retry();
    await expect(failing.locator('main').getByRole('region', { name: 'Goals', exact: true })).toBeVisible();
    await failing.waitForTimeout(500);
    expect(await stageTop(failing), 'no later scroll past the decisions').toBe(0);
    expect(await focused(failing)).not.toBe('Goals');
    await failing.close();

    // A network miss Safari passes over in silence drops the move as well.
    const missing = await phone.newPage();
    let dropped = 0;
    await missing.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] === 'board' && dropped++ === 0) return route.abort('failed');
      await route.continue();
    });
    await login(missing, f);
    await region(missing).getByRole('button', { name: 'Go to goals', exact: true }).tap();
    await expect(missing.locator('main').getByRole('region', { name: 'Goals', exact: true })).toBeVisible();
    expect(dropped, 'the first board read was dropped, and a later one brought the board').toBeGreaterThanOrEqual(2);
    await missing.waitForTimeout(500);
    expect(await stageTop(missing), 'no later scroll past the decisions after a silent miss').toBe(0);
    expect(await focused(missing)).not.toBe('Goals');
    await missing.close();

    // The desktop board skips the same list from its head, by keyboard as well.
    const wide = await desk.newPage();
    await login(wide, f);
    await expect(wide.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expect(cards(wide)).toHaveCount(10);
    expect(await goalsTop(wide), 'the goals start below the first screen of the desktop').toBeGreaterThanOrEqual(800);
    const skip = region(wide).getByRole('button', { name: 'Go to goals', exact: true });
    await expect(skip).toBeInViewport();
    await skip.focus();
    await wide.keyboard.press('Enter');
    await expect.poll(() => focused(wide)).toBe('Goals');
    const landed = wide.locator('main').getByRole('region', { name: 'Goals', exact: true });
    await expect(landed.getByText('Goals', { exact: true }), 'the Goals heading is wholly on the desktop screen').toBeInViewport({ ratio: 1 });
    await expect(landed.getByRole('link', { name: 'First use works' }), 'the first goal link is wholly on the desktop screen').toBeInViewport({ ratio: 1 });
    await wide.screenshot({ path: info.outputPath('goals-jump-after-1280x800.png') });
  } finally { await phone.close(); await desk.close(); await f.close(); }
});

test('a closed goal still awaiting a decision keeps its card on Goals and stays where the jump goes', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const desk = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  try {
    await f.start();
    const wide = await desk.newPage();
    await f.connect(wide);
    await f.say(wide, 'Make first use work without my help.');
    await f.enroll();
    // The goal's only task is accepted while its question is still open, so the goal closes awaiting a decision.
    const own = (await f.apply('commander', { operation: 'open', title: 'Readable board on a phone', body: 'Readable board on a phone', requirements: 'Inspect the board.', consumer: 'commander', session: null })).result.object as string;
    const sortie = (await f.apply('fixture-codex', { operation: 'take', task: own, expected: f.thread(own).basis.task!.expected })).result.key as string;
    const report = (await f.apply('fixture-codex', { operation: 'report', task: own, expected: f.thread(own).basis.task!.expected, sortie, summary: 'Ready.', evidence: [{ reference: 'browser fixture', observation: 'Delivered.' }] })).result.key as string;
    await f.apply('fixture-codex', { operation: 'question', thread: own, basis: f.thread(own).basis, body: 'Which boundary?', options: [], respondent: 'commander', affects: [{ kind: 'task', id: own }], supersedes: null });
    await f.apply('commander', { operation: 'assess', task: own, expected: f.thread(own).basis.task!.expected, report, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'browser fixture', observation: 'Counterexample: nothing delivered.\nRuled out by reading the result.' }] });
    expect(f.show().goals.every(g => g.closed), 'no goal is open').toBe(true);

    await wide.goto(`${f.origin}/agent-company/`);
    const closed = (page: Page) => page.locator('main').getByRole('region', { name: 'Goals', exact: true }).locator('[data-closed]');
    await expect(closed(wide)).toHaveText('Closed · awaiting a decision');
    const skip = region(wide).getByRole('button', { name: 'Go to goals', exact: true });
    await expect(skip).toBeVisible();
    await skip.click();
    await expect.poll(() => focused(wide)).toBe('Goals');
    await expect(closed(wide)).toBeInViewport({ ratio: 1 });
    await expect(wide.getByRole('status').filter({ hasText: 'No goal is open here.' })).toHaveCount(0);

    // From the phone's first read the one tap lands on the same closed card, not on a notice that nothing is there.
    const touch = await phone.newPage();
    await login(touch, f);
    await region(touch).getByRole('button', { name: 'Go to goals', exact: true }).tap();
    await expect.poll(() => focused(touch)).toBe('Goals');
    await expect(closed(touch)).toBeInViewport({ ratio: 1 });
    await expect(touch.getByRole('status').filter({ hasText: 'No goal is open here.' })).toHaveCount(0);
  } finally { await phone.close(); await desk.close(); await f.close(); }
});

test('with no goal open the desktop offers no jump and the phone says so after the one read', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const desk = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  try {
    await f.start();
    const wide = await desk.newPage();
    await f.connect(wide);
    const thread = await f.say(wide, 'Make first use work without my help.');
    await f.enroll(); await f.frame(thread);
    await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: 'Which scope is reserved?', options: ['A', 'B'], respondent: 'commander', affects: [], supersedes: null });
    await wide.goto(`${f.origin}/agent-company/`);
    await expect(cards(wide)).toHaveCount(1);
    await expect(wide.locator('main').getByRole('region', { name: 'Goals', exact: true })).toHaveCount(0);
    await expect(region(wide).getByRole('button', { name: 'Go to goals', exact: true })).toBeHidden();

    // The first read cannot know that no goal is open, so it offers the jump; the board it reads says there is none.
    const touch = await phone.newPage();
    await login(touch, f);
    const jump = region(touch).getByRole('button', { name: 'Go to goals', exact: true });
    await jump.tap();
    const none = touch.getByRole('status').filter({ hasText: 'No goal is open here.' });
    await expect(none).toBeInViewport();
    await expect.poll(() => touch.evaluate(() => document.activeElement?.textContent)).toBe('No goal is open here.');
    await expect(jump).toBeHidden();
    await expect(cards(touch)).toHaveCount(1);
    // Moving on clears it.
    await touch.getByRole('form', { name: 'New request composer', exact: true }).getByRole('textbox').first().tap();
    await expect(none).toHaveCount(0);
  } finally { await phone.close(); await desk.close(); await f.close(); }
});

test('a widened screen reads the full board, a failed read recovers, and a refused key leaves nothing for another identity', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    const page = await phone.newPage();
    await login(page, f);
    await f.whole(page);
    const thread = await f.say(page, 'Make first use work without my help.');
    await f.enroll();
    const id = (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: 'Which scope is reserved?', options: ['A', 'B'], respondent: 'commander', affects: [], supersedes: null })).key as string;

    // A first view still on its way when the screen widens is not drawn; the full board is read next.
    const touch = await phone.newPage();
    const reads = record(touch);
    let hold: () => void = () => {};
    const held = new Promise<void>(resolve => { hold = resolve; });
    await touch.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] === 'first') await held;
      await route.continue();
    });
    await touch.goto(`${f.origin}/agent-company/`);
    await touch.getByLabel('Access key', { exact: true }).fill(f.token);
    await touch.getByRole('button', { name: 'Connect', exact: true }).click();
    await touch.setViewportSize({ width: 1280, height: 800 });
    hold();
    await expect(touch.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expect(touch.getByRole('status').filter({ hasText: 'Only decisions and boards are loaded.' })).toHaveCount(0);
    await expect.poll(() => reads.map(read => read.view).slice(0, 2)).toEqual(['first', 'board']);
    await touch.close();

    // A refused key clears the first view; another identity then sees only its own decisions.
    const other = await phone.newPage();
    await login(other, f);
    const card = other.locator(`[data-decision="${id}"]`);
    await expect(card).toBeVisible();
    // An unavailable workspace keeps the last first view on screen and the next poll recovers it.
    await other.route('**/api/state', route => route.fulfill({ status: 503, contentType: 'application/json', body: '{}' }));
    await expect(other.getByRole('status').filter({ hasText: 'Workspace unavailable (503).' })).toBeVisible();
    await expect(card).toBeVisible();
    await other.unroute('**/api/state');
    await expect(other.getByRole('status').filter({ hasText: 'Workspace unavailable (503).' })).toHaveCount(0);
    await expect(card).toBeVisible();
    await other.route('**/api/state', route => route.request().headers()['ac-view'] === 'board'
      ? route.fulfill({ status: 401, contentType: 'application/json', body: '{"error":"refused"}' }) : route.continue());
    await other.getByRole('button', { name: 'History', exact: true }).tap();
    await expect(other.getByLabel('Access key', { exact: true })).toBeVisible();
    await expect(card).toBeHidden();
    await other.unroute('**/api/state');
    const worker = readFileSync(join(f.store, 'credentials/fixture-claude.key'), 'utf8').trim();
    await other.getByLabel('Access key', { exact: true }).fill(worker);
    await other.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(other.getByRole('region', { name: 'Decisions waiting for you', exact: true })).toContainText('No decision is waiting for you.');
    await expect(card).toHaveCount(0);
    await f.whole(other);
    await expect(other.getByRole('button', { name: 'History', exact: true })).toHaveAttribute('aria-expanded', 'false');
  } finally { await phone.close(); await f.close(); }
});

test('searching conversations or text kept by a composer on this phone reads the full board', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    const page = await phone.newPage();
    const reads = record(page);
    await login(page, f);
    await f.whole(page);
    await f.say(page, 'Make first use work without my help.');
    await f.enroll();

    reads.length = 0;
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.getByRole('status').filter({ hasText: 'Only decisions and boards are loaded.' })).toBeVisible();
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('first use');
    const matches = page.getByRole('region', { name: 'Matching conversations', exact: true });
    await expect(matches.getByRole('link').first()).toContainText('Make first use work');
    await expect.poll(() => reads.map(read => read.view)).toEqual(['first', 'board']);

    // A request typed but not yet kept by the workspace lives only on this device; the page opens on it as before.
    await page.evaluate(() => localStorage.setItem('ac.compose.board.main', JSON.stringify({ body: 'Half a request' })));
    reads.length = 0;
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expect(page.getByRole('status').filter({ hasText: 'Only decisions and boards are loaded.' })).toHaveCount(0);
    await expect.poll(() => reads.map(read => read.view)).toEqual(['first', 'board']);
  } finally { await phone.close(); await f.close(); }
});

// A goal of a repository whose slug is 32 characters: the wait, the repository and the goal share one row at each width the commander uses.
// Beside it a redone decision with a long goal and a board's replacement question, whose notes take their own row.
test('a decision card reads its wait, a long repository and its goal on one row on a phone', async ({ browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const slug = 'installation-observations-review';
  const long = 'First use works without my help on the second machine';
  try {
    await f.start();
    await f.apply('commander', { operation: 'repository', slug, remote: null, reason: 'A goal of another repository.' });
    const setup = await browser.newPage();
    await f.connect(setup);
    const first = await f.say(setup, 'Make first use work without my help.');
    await setup.close();
    await f.enroll(); await f.frame(first);
    const source = f.show().comments[0].source;
    const ask = async (thread: string, body: string) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body, options: ['Installation only', 'Whole first use'], respondent: 'commander', affects: [], supersedes: null })).key as string;
    const goalTask = async (title: string) => {
      const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: f.thread(first).basis, mission: null, mission_revision: null, repository: slug, title, intent: 'Own installation failures.', source, reason: 'Interpret the original request' })).result.object as string;
      const task = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: f.thread(first).basis, mission: goal, mission_revision: 1, repository: slug, title: `Observe ${title}`, requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
      return { goal, task };
    };
    const short = await goalTask('First use works');
    const plain = await ask(short.task, 'Which scope is reserved for this observation?');
    const redone = await goalTask(long);
    const mending = await ask(redone.task, 'Keep the old installer log until the repair lands?');
    await f.apply('commander', { operation: 'request_mend', thread: redone.task, question: mending, reason: 'Say which log.' });
    const replaced = await ask(first, 'Read the pages in the order of the legacy board?');
    await f.apply('commander', { operation: 'request_mend', thread: first, question: replaced, reason: 'Name the order.' });
    await f.apply('fixture-codex', { operation: 'comment', thread: first, body: 'Redo this decision: name the order.' });
    const replacing = await ask(first, 'Read the pages top to bottom, decisions first?');
    for (const [width, height, touch] of [[390, 844, true], [844, 390, true], [1280, 800, false], [320, 640, true]] as const) {
      const context = await browser.newContext({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
      const page = await context.newPage();
      await login(page, f);
      if (width <= 390) await expect(page.getByRole('status').filter({ hasText: 'Only decisions and boards are loaded.' })).toBeVisible();
      await expect(cards(page)).toHaveCount(3);
      const card = (id: string) => region(page).locator(`[data-decision="${id}"]`);
      await expect(card(mending).locator('.facts b')).toContainText('Redoing with');
      await expect(card(replacing).locator('.facts')).toContainText('This question replaces an earlier decision.');
      const repository = card(plain).getByRole('link', { name: slug, exact: true });
      const named = card(plain).getByRole('link', { name: 'First use works', exact: true });
      await expect(repository).toHaveAttribute('href', `/agent-company/${slug}`);
      await expect(named).toHaveAttribute('href', `/agent-company/${slug}/mission:${short.goal}`);
      await expect(card(mending).getByRole('link', { name: long, exact: true })).toHaveAttribute('href', `/agent-company/${slug}/mission:${redone.goal}`);
      await expect(card(replacing).getByRole('link', { name: 'Main', exact: true })).toBeVisible();
      // Each row: the facts after any note, their offsets from the wait, and the space the wait's column takes beyond its words.
      const rows = await region(page).locator('.facts').evaluateAll(all => all.map(row => {
        const facts = [...row.children].filter(child => !child.matches('b, .replaces'));
        const boxes = facts.map(child => child.getBoundingClientRect());
        const time = row.querySelector('time')!;
        const words = document.createRange(); words.selectNodeContents(time);
        const spare = Math.round(Math.min(boxes[1]!.left, time.getBoundingClientRect().right) - Math.max(words.getBoundingClientRect().right, time.getBoundingClientRect().left + parseFloat(getComputedStyle(time).minWidth || '0')));
        const lines = [...boxes].sort((a, b) => a.top - b.top).reduce((count, box, i, sorted) => count + (i && box.top >= sorted[i - 1]!.bottom ? 1 : 0), 1);
        // A label shown beside its name keeps to one line; at 650px and narrower it is clipped for screen readers.
        const labels = [...row.querySelectorAll('.label')].filter(label => getComputedStyle(label).position !== 'absolute').map(label => label.getBoundingClientRect().height < 1.8 * parseFloat(getComputedStyle(label).fontSize));
        return { lines, labels, height: Math.round(Math.max(...boxes.map(box => box.bottom)) - Math.min(...boxes.map(box => box.top))), spare, overflow: row.scrollWidth - row.clientWidth };
      }));
      const links = await card(plain).locator('.facts a').evaluateAll(all => all.map(link => { const r = link.getBoundingClientRect(); return { name: link.textContent, title: link.getAttribute('title'), width: Math.round(r.width), height: Math.round(r.height), clipped: link.scrollWidth > link.clientWidth, ellipsis: getComputedStyle(link).textOverflow === 'ellipsis' }; }));
      const sideways = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      console.log(JSON.stringify({ width, height, rows, links, sideways }));
      await page.evaluate(() => scrollTo(0, 0));
      await region(page).screenshot({ path: info.outputPath(`decisions-${width}x${height}.png`) });
      await card(replacing).screenshot({ path: info.outputPath(`replacing-${width}x${height}.png`) });
      await page.screenshot({ path: info.outputPath(`level0-${width}x${height}.png`), fullPage: true });
      // Soft, so a run on an earlier revision still photographs every width and lists each departure.
      expect.soft(sideways, 'no sideways scroll').toBeLessThanOrEqual(0);
      for (const row of rows) {
        expect.soft(row.overflow).toBeLessThanOrEqual(0);
        expect.soft(row.spare, `${width}: no gap after the wait`).toBeLessThanOrEqual(1);
        expect.soft(row.labels.every(Boolean), `${width}: each shown label on one line`).toBe(true);
        if (touch) {
          expect.soft(row.lines, `${width}: wait, repository and goal on one row`).toBe(1);
          expect.soft(row.height, `${width}: one touch row`).toBe(44);
        }
      }
      // A desktop row keeps whole names and wraps only when they do not fit.
      if (!touch) expect.soft(rows[0]!.lines).toBe(1);
      for (const link of links) {
        expect.soft(link.title, 'the full name stays with the link').toBe(link.name);
        if (link.clipped) expect.soft(link.ellipsis, 'a shortened name ends in an ellipsis').toBe(true);
        expect.soft(link.width).toBeGreaterThanOrEqual(44);
        if (touch) expect.soft(link.height).toBe(44);
      }
      await card(plain).locator('a.grounds').focus();
      await page.keyboard.press('Tab');
      await expect.soft(repository).toBeFocused();
      await page.keyboard.press('Tab');
      await expect.soft(named).toBeFocused();
      if (touch) {
        await repository.tap();
        await expect(page).toHaveURL(new RegExp(`/agent-company/${slug}$`));
      }
      await context.close();
    }
  } finally { await f.close(); }
});
