import { test, expect, type Locator, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { stood } from './comment-fixture.ts';
import { expectState, Fixture, pauseClock, recordState, workspaceTest } from './workspace-fixture.ts';
import { mergeScreen, type Workspace } from '../src/workspace.ts';

const SIZES = [[390, 664], [1280, 800]] as const;
const LONG = 'Delete_at_once_without_keeping_anything_at_all_even_when_a_failure_was_reported_in_between_runs';
const region = (page: Page) => page.getByRole('region', { name: 'Decisions waiting for you', exact: true });
const cards = (page: Page) => region(page).locator('[data-decision]');
const noShortcut = (page: Page) => region(page).getByRole('button', { name: 'Go to goals', exact: true });
const overflow = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);

for (const pressing of [false, true]) test(`a choice on a phone stays put when the whole conversation replaces its preview${pressing ? ' under a finger' : ''}`, async ({ browser }) => {
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await phone.newPage();
  try {
    await f.start();
    await login(page, f);
    await f.whole(page);
    // Written after the phone loaded, so the page holds the conversation only as a preview.
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: pressing ? 'Keep the installer log?' : 'Keep the installer log? '.repeat(200), session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const question = (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Keep the installer log after a successful run?', options: ['Keep for a week', 'Keep the last three'], respondent: 'commander', affects: [], supersedes: null })).key as string;
    await expect(cards(page)).toHaveCount(1);
    let release = () => {};
    const held = new Promise<void>(done => { release = done; });
    await page.route('**/api/state*', async route => { await held; await route.continue(); });
    let answers = 0;
    page.on('request', r => { if (r.method() === 'POST' && r.url().endsWith('/api/commands')) answers++; });
    await cards(page).first().getByRole('link', { name: 'Open decision', exact: true }).tap();
    const full = page.locator(`[data-decision-target="${question}"]`);
    const choice = full.getByRole('button', { name: 'Keep the last three', exact: true });
    const previews = page.locator('[data-preview="true"]');
    await expect(choice).toBeInViewport({ ratio: 1 });
    await expect(previews).not.toHaveCount(0);
    // The pane can still be settling into place from being opened.
    let before = await choice.boundingBox();
    await expect.poll(async () => { const last = before; before = await choice.boundingBox(); return before!.y - last!.y; }, { intervals: [200] }).toBe(0);
    // The line that says the rest is loading must not cover the last line.
    const covered = await page.locator('.pane-body').evaluate(body => {
      const at = body.scrollTop;
      body.scrollTop = body.scrollHeight;
      const under = body.firstElementChild!.getBoundingClientRect().bottom - body.parentElement!.querySelector('.jump.filling')!.getBoundingClientRect().top;
      body.scrollTop = at;
      return under;
    });
    expect(covered).toBeLessThanOrEqual(0);
    await expect.poll(() => choice.boundingBox().then(box => box!.y)).toBe(before!.y);
    if (pressing) {
      // A choice counts only once it has stood still, and the look under the loading line just scrolled it.
      await stood(choice);
      expect((await choice.boundingBox())!.y).toBe(before!.y);
      const touch = await phone.newCDPSession(page);
      await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: before!.x + before!.width / 2, y: before!.y + before!.height / 2 }] });
      release();
      await expect(previews).toHaveCount(0);
      await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await expect.poll(() => answers).toBe(1);
      await expect(cards(page)).toHaveCount(0);
      expect(answers).toBe(1);
    } else {
      release();
      await expect(previews).toHaveCount(0);
      expect((await choice.boundingBox())!.y).toBe(before!.y);
    }
  } finally { await phone.close(); await f.close(); }
});

test('level 0 starts with the decisions waiting for the commander, answers and refusals stay in the full view', async ({ page, browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const touch = await phone.newPage();
  await touch.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const ask = async (thread: string, body: string, options: string[], respondent = 'commander', grounds?: string) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options, respondent, grounds, affects: [], supersedes: null })).key as string;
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
    await f.start();
    for (const view of [page, touch]) {
      await login(view, f);
      await expect(region(view)).toBeVisible();
      await expect(noShortcut(view)).toHaveCount(0);
      await f.whole(view);
    }
    const first = await f.say(page, 'Make first use work without my help.');
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await f.enroll(); await f.frame(first);
    const source = (await f.state()).comments[0].source;
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: (await f.thread(first)).basis, mission: null, mission_revision: null, title: 'Original installation mission', intent: 'Own installation failures.', source, reason: 'Interpret the original request' });
    await f.apply('commander', { operation: 'place_goal', mission: goal.result.object, area: 'board', previous: null, reason: 'Short navigation label.', mission_revision: 1, display_title: 'First use works' });
    const task = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: (await f.thread(first)).basis, mission: goal.result.object, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
    await page.goto(`${f.origin}/agent-company/`);
    await expect(region(page)).toContainText('No decision is waiting for you.');
    await expect(page).toHaveTitle('Agent Company');
    await expect(page.locator(`[data-goal="${goal.result.object}"] .goal-head a`).first()).toBeInViewport({ ratio: 1 });
    await touch.goto(`${f.origin}/agent-company/`);
    await f.whole(touch);
    await expect(touch.locator(`[data-goal="${goal.result.object}"] .goal-head a`).first()).toBeInViewport({ ratio: 1 });
    await expect(page.locator('main').getByRole('region', { name: 'Decisions waiting for you', exact: true })).toBeVisible();
    await expect(page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('region', { name: 'Decisions waiting for you', exact: true })).toHaveCount(0);
    await expect(page.locator(`[data-goal="${goal.result.object}"] .goal-head a`).first()).toHaveText('First use works');
    await shots('none', 0);

    const one = await ask(first, 'Which scope is reserved for this observation?', ['Installation only', 'Whole first use']);
    const card = cards(page).first();
    await expect(card.getByText('Which scope is reserved for this observation?', { exact: true })).toBeVisible();
    await expect(card.locator('time')).toHaveText(/^Waiting \d+m$/);
    await expect(card.getByText('Board Main')).toBeVisible();
    await expect(card.locator('a.grounds')).toHaveAttribute('href', `/agent-company/other/${first}?decision=${one}`);
    await expect(page).toHaveTitle('(1) Agent Company');
    await expect(region(page).locator('.head')).toContainText('1 waiting');
    await shots('one', 1);

    const two = await ask(task, '릴리스 노트에 내부 리팩터링도 적습니까, 아니면 사용자가 보는 변화만 적습니까?', []);
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Keep the installer log?', session: 'fixture-codex' })).result.thread as string;
    const three = await ask(other, 'Keep the installer log after a successful run?', ['Keep for a week', 'Keep the last three', LONG]);
    const elsewhere = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'A matter for the other session', session: 'fixture-codex' })).result.thread as string;
    await ask(elsewhere, 'A question for another respondent', ['Yes', 'No'], 'fixture-claude');
    const judged = (await f.apply('fixture-codex', { operation: 'open', title: 'Human review result', body: 'Deliver the human review result', requirements: 'Inspect the actual result.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
    const take = await f.apply('fixture-codex', { operation: 'take', task: judged, expected: (await f.thread(judged)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: judged, expected: (await f.thread(judged)).basis.task!.expected, sortie: take.result.key, summary: 'Ready for the commander.', evidence: [{ reference: 'browser fixture', observation: 'Delivered result awaiting assessment.' }] });
    expect((await f.state()).decisions!).toEqual([{ question: one, thread: first, goal: null, repository: null }, { question: two, thread: task, goal: goal.result.object, repository: 'ac' }, { question: three, thread: other, goal: null, repository: null }]);
    await expect(cards(page)).toHaveCount(3);
    expect(await cards(page).evaluateAll(all => all.map(card => card.getAttribute('data-decision')))).toEqual([one, two, three]);
    const written = region(page).locator(`[data-decision="${two}"]`);
    await expect(written.getByText('Goal First use works')).toBeVisible();
    await expect(written.getByText('Repository ac')).toBeVisible();
    await expect(written.getByRole('link', { name: 'Open decision', exact: true })).toHaveAttribute('href', `/agent-company/ac/mission:${goal.result.object}/${task}?decision=${two}`);
    await expect(region(page).getByText('A question for another respondent')).toHaveCount(0);
    const also = region(page).locator('[data-also]');
    await expect(also).toHaveAttribute('data-also', judged);
    await expect(also).toContainText('Your assessment');
    await expect(page).toHaveTitle('(4) Agent Company');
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
    await (await stood(full.getByRole('button', { name: 'Keep the last three', exact: true }))).tap();
    await expect(log).toHaveCount(0);
    await touch.getByRole('button', { name: 'Close conversation', exact: true }).tap();
    await expect(cards(page).filter({ hasText: 'Keep the installer log after a successful run?' })).toHaveCount(0);
    const answered = await f.state();
    const answer = answered.comments.find(c => c.id === answered.questions.find(q => q.id === three)!.answer)!;
    expect([answer.thread, answer.actor, answer.body]).toEqual([other, 'commander', 'Keep the last three']);

    await written.getByRole('link', { name: 'First use works', exact: true }).click();
    await expect(page).toHaveURL(new RegExp(`/agent-company/ac/mission:${goal.result.object}$`));
    await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();

    const secondTask = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: (await f.thread(first)).basis, mission: goal.result.object, mission_revision: 1, title: 'Second observation', requirements: 'Another caller to retain.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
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
    await page.route('**/api/commands', async route => { held = await choice.isDisabled(); await f.apply('fixture-codex', { operation: 'revise', task: secondTask, expected: (await f.thread(secondTask)).basis.task!.expected, title: 'Second observation', requirements: 'Changed criteria after the question.', consumer: 'fixture-claude', reason: 'The requirements changed.' }); await route.continue(); }, { times: 1 });
    await (await stood(choice)).click();
    await expect(detail.getByRole('status')).toContainText('must be asked again');
    expect(held).toBe(true);
    await expect(cards(page)).toHaveCount(2);
    expect((await f.state()).questions.find(q => q.id === four)!.answer).toBeNull();
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await cards(page).first().getByRole('link', { name: 'Open decision' }).click();
    await (await stood(page.locator(`[data-decision-target="${one}"]`).getByRole('button', { name: 'Installation only', exact: true }))).click();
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
    expect([(await f.state()).comments.at(-1)!.thread, (await f.state()).comments.at(-1)!.body]).toEqual([task, '하']);
    expect(await touch.evaluate(id => localStorage.getItem(`ac.answer.${id}`), two)).toBeNull();
    await expect(region(page)).toContainText('1 conversation needs you');
    await expect(also).toHaveAttribute('data-also', judged);
    await expect(also).toContainText('Human review result');
    await expect(page).toHaveTitle('(1) Agent Company');
  } finally { await phone.close(); await f.close(); }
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
      const question = (await f.state()).questions.at(-1)!;
      await f.apply('commander', { operation: 'answer', thread, question: question.id, basis: question.response_basis, body });
      return question.id;
    };
    ask(thread);
    const source = await answer('Only after a trial.');
    const title = '설치 계획 (v1.2+)';
    const publish = async (markdown: string) => {
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis, title, markdown, critique: { required: 0, reason: 'Routine fixture', exception: null } });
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
    const original = (await f.state()).wiki.publications.find(p => p.id === id)!;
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

    const issueView = await f.state();
    issueView.questions.at(-1)!.about = { kind: 'issue', id: 'https://github.com/example/project/issues/42' };
    await page.route('**/api/state', route => route.fulfill({ json: issueView }));
    await page.goto(root);
    const issueCard = page.locator(`[data-decision="${issueView.questions.at(-1)!.id}"]`);
    const issueLink = issueCard.getByRole('link', { name: 'Issue · https://github.com/example/project/issues/42 ↗' });
    await expect(issueLink).toHaveAttribute('href', 'https://github.com/example/project/issues/42');
    await page.unroute('**/api/state');

    const conflict = await f.state();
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
    const snapshot = await f.state();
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

    await f.apply('fixture-codex', { operation: 'comment', thread: other, body: `${'Long '.repeat(200)}ending.` });
    ask(thread, '--grounds', 'Long grounds. '.repeat(80));
    await answer('A long answer. '.repeat(80));
    const whole = await f.state();
    for (const selected of ['', other, thread]) {
      const narrow = await (await fetch(f.origin + '/agent-company/api/state', { headers: { Authorization: `Bearer ${f.token}`, 'AC-View': 'board', 'AC-Refresh': '1', ...selected && { 'AC-Thread': selected, 'AC-After-Amendment': '0' } } })).json() as Workspace & { screen: true };
      const merged = mergeScreen(whole, narrow);
      for (const part of ['proposals', 'publications', 'decisions_made'] as const) expect(merged.wiki[part], `${part}, reading ${selected || 'nothing'}`).toEqual(whole.wiki[part]);
      expect(merged.questions).toEqual(whole.questions);
    }
    await page.goto(`${root}other/${thread}`);
    await page.getByRole('button', { name: 'Knowledge', exact: true }).click();
    const made = page.getByRole('region', { name: 'Decisions Made' });
    await expect(made).toContainText('Only after a trial.');
    await made.evaluate(section => { new MutationObserver(() => { if (!section.isConnected) document.body.dataset.lost = 'yes'; }).observe(document.body, { childList: true, subtree: true }); });
    await page.getByRole('textbox', { name: 'Find a conversation' }).fill('Heard while reading');
    const searched = page.waitForResponse(async response => response.url().includes('/api/find') && (await response.text()).includes('Heard while reading.'), { timeout: 20000 });
    const read = searched.then(() => page.waitForResponse(response => response.url().endsWith('/api/state') && response.request().headers()['ac-thread'] === thread, { timeout: 20000 }));
    await f.apply('fixture-codex', { operation: 'comment', thread: other, body: 'Heard while reading.' });
    await read;
    await expect(page.getByRole('region', { name: 'Matching conversations' })).toContainText('Heard while reading', { timeout: 15000 });
    await expect(made).toContainText('Only after a trial.');
    await expect(page.locator('body')).not.toHaveAttribute('data-lost');
  } finally { await f.close(); }
});

const GROUNDS = 'The installer failed twice on a clean phone.\n\nThe last sentence of the grounds is here.';
const BODY = 'Which scope is reserved for this observation?\nThe second line of the question stays readable.\nA third line.\nThe last line of the question body.';

async function login(page: Page, f: Fixture, token = f.token) {
  await page.goto(`${f.origin}/agent-company/`);
  await page.getByLabel('Access key', { exact: true }).fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
}

test('a poll that a tap overtakes is given up without a failure', async ({ browser }) => {
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Alpha plan', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const id = (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: BODY, options: ['Installation only'], respondent: 'commander', grounds: GROUNDS, affects: [], supersedes: null })).key as string;
    const touch = await phone.newPage();
    await login(touch, f);
    const card = touch.locator(`[data-decision="${id}"]`);
    await card.getByRole('link', { name: 'Read grounds' }).tap();
    const answer = card.getByRole('button', { name: 'Answer in the conversation ↗', exact: true });
    await expect(answer).toBeVisible();
    const reads = recordState(touch), polled = Promise.withResolvers<void>();
    await touch.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] !== 'first') return route.continue();
      polled.resolve();
    });
    await polled.promise;
    await answer.tap();
    await expect(touch.getByRole('form', { name: 'Decision answer composer', exact: true })).toBeVisible();
    await expectState(reads, 'board');
    expect(reads[0]!.cancelled).toBe(true);
  } finally { await phone.close(); await f.close(); }
});

test('a phone first reads only its decisions and boards, and the rest when it is asked for', async ({ page, browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Make first use work without my help.');
    await f.enroll(); await f.frame(thread);
    const source = (await f.state()).comments[0].source;
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'Original installation mission', intent: 'Own installation failures.', source, reason: 'Interpret the original request' });
    await f.apply('commander', { operation: 'place_goal', mission: goal.result.object, area: 'board', previous: null, reason: 'Short navigation label.', mission_revision: 1, display_title: 'First use works' });
    await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goal.result.object, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' });
    const id = (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: BODY, options: ['Installation only', 'Whole first use'], respondent: 'commander', grounds: GROUNDS, affects: [], supersedes: null })).key as string;

    // Finish the receiver write before measuring an unchanged first-view poll.
    await f.receiverRecorded();
    const touch = await phone.newPage();
    const reads = recordState(touch);
    await login(touch, f);
    const decisions = touch.getByRole('region', { name: 'Decisions waiting for you', exact: true });
    const card = decisions.locator(`[data-decision="${id}"]`);
    await expect(card).toBeVisible();
    await expect(touch.getByRole('status').filter({ hasText: 'Open goals and conversations' })).toBeVisible();
    await expect(touch.getByRole('form', { name: 'New request composer', exact: true })).toBeInViewport({ ratio: 1 });
    await expect(touch).toHaveTitle('(1) Agent Company');
    await touch.screenshot({ path: info.outputPath('first-390x844.png') });

    await card.getByRole('link', { name: 'Read grounds' }).tap();
    await expect(card.getByText('The last line of the question body.')).toBeVisible();
    await expect(card.getByText('The last sentence of the grounds is here.')).toBeVisible();
    await expect(card.getByRole('group', { name: 'Choices' })).toContainText('Whole first use');
    await touch.screenshot({ path: info.outputPath('first-grounds-390x844.png'), fullPage: true });

    await touch.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    const menu = touch.getByRole('navigation', { name: 'Whiteboards', exact: true });
    await expect(menu.getByRole('link', { name: 'First use works' })).toBeVisible();
    await expect(menu.getByRole('link', { name: 'Everything else' })).toBeVisible();
    await touch.screenshot({ path: info.outputPath('first-menu-390x844.png') });
    // Wait out at least one poll: a poll asks for the first view again and an unchanged one costs only its headers.
    await touch.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await expect.poll(() => reads.length).toBeGreaterThan(1);
    await expectState(reads, 'first');
    const cumulative = reads.filter(read => !read.stale).reduce((sum, read) => sum + read.bytes, 0);
    info.attachments.push({ name: 'first-reads.json', contentType: 'application/json', body: Buffer.from(JSON.stringify({ reads, cumulative })) });
    expect(cumulative).toBeLessThan(23000);
    expect(reads.reduce((sum, read) => sum + read.bytes, 0)).toBeLessThan(46000);

    // Answering opens the conversation on the full board, at the decision, with the answer form.
    const beforeAnswer = reads.length;
    await card.getByRole('button', { name: 'Answer in the conversation ↗', exact: true }).tap();
    const pane = touch.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await expect(pane.getByRole('button', { name: 'Whole first use', exact: true })).toBeVisible();
    await expect(pane.getByRole('textbox').first()).toBeVisible();
    await expectState(reads, 'first', 'board');
    expect(reads.findIndex(read => read.view === 'board'), `views through the answer: ${JSON.stringify(reads)}`).toBeGreaterThanOrEqual(beforeAnswer);

    // A link that names a place reads the full board as before.
    await touch.goto('about:blank');
    reads.length = 0;
    await touch.goto(`${f.origin}/agent-company/other/${thread}?decision=${id}`);
    await expect(pane.getByRole('button', { name: 'Whole first use', exact: true })).toBeVisible();
    await expectState(reads, 'board');

    // Leave the previous full-board document and its polling before arming this measurement.
    await touch.goto('about:blank');
    reads.length = 0;
    await touch.goto(`${f.origin}/agent-company/`);
    await expect(touch.getByRole('status').filter({ hasText: 'Open goals and conversations' })).toBeVisible();
    await expectState(reads, 'first');
    await touch.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await expect(touch.getByRole('textbox', { name: 'Find a conversation', exact: true })).toBeVisible();
    await expectState(reads, 'first');

    const beforeSearch = reads.length;
    await touch.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('first use');
    const matches = touch.getByRole('region', { name: 'Matching conversations', exact: true });
    await expect(matches.getByRole('link').first()).toContainText('Make first use work');
    await expectState(reads, 'first', 'board');
    const searchBoard = reads.findIndex(read => read.view === 'board');
    expect(searchBoard, `views through the search: ${JSON.stringify(reads)}`).toBeGreaterThanOrEqual(beforeSearch);

    // A request typed but not yet kept by the workspace lives only on this device; the page opens on it as before.
    await touch.evaluate(() => localStorage.setItem('ac.compose.board.main', JSON.stringify({ body: 'Half a request' })));
    await touch.goto('about:blank');
    reads.length = 0;
    await touch.goto(`${f.origin}/agent-company/`);
    await expect(touch.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expectState(reads, 'first', 'board');
    const draftBoard = reads.findIndex(read => read.view === 'board');
    expect(reads[0]!.completedOrder, 'the first view completed before the full board started').not.toBeNull();
    expect(reads[draftBoard]!.startedOrder).toBeGreaterThan(reads[0]!.completedOrder!);
    await touch.evaluate(() => localStorage.removeItem('ac.compose.board.main'));

    // A written draft keeps the full board from the start of the next visit; the first view is never drawn.
    await f.keep('commander', '0f8fad5b-d9cb-469f-a165-70867728950e', 0, { operation: 'comment', thread, body: 'Not sent yet' });
    await touch.goto('about:blank');
    reads.length = 0;
    await touch.goto(`${f.origin}/agent-company/`);
    await expect(touch.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expectState(reads, 'first', 'board');
  } finally { await phone.close(); await f.close(); }
});

test('a long decision list keeps the goals one open away from the phone first read and on the desktop board', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const desk = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  try {
    await f.start();
    const setup = await desk.newPage();
    await f.connect(setup);
    const thread = await f.say(setup, 'Make first use work without my help.');
    await f.enroll();
    const source = (await f.state()).comments[0].source;
    const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object as string;
    await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goal, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: null });
    // Ten decisions, each on its own conversation, make the list longer than any first screen.
    for (let n = 1; n <= 10; n++) {
      const own = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goal, mission_revision: 1, title: `Choice ${n}`, requirements: 'Inspect the board.', consumer: 'commander', session: null })).result.object as string;
      await f.apply('fixture-codex', { operation: 'question', thread: own, basis: (await f.thread(own)).basis, body: `Decision ${n}: which of the two installation paths should the company keep once the failed caller is retained and the cause is named?`, options: ['Keep the first', 'Keep the second'], respondent: 'commander', affects: [], supersedes: null });
    }

    for (const context of [phone, desk]) {
      const page = await context.newPage();
      const reads: string[] = [];
      page.on('request', r => { if (r.url().endsWith('/api/state')) reads.push(r.headers()['ac-view'] ?? 'full'); });
      await pauseClock(page);
      await login(page, f);
      await expect(cards(page)).toHaveCount(10);
      await expect(noShortcut(page)).toHaveCount(0);
      if (context === phone) { await expect(page.getByRole('button', { name: 'Open goals and conversations', exact: true })).toBeVisible(); }
      const goals = page.getByRole('main').getByRole('region', { name: 'Goals', exact: true });
      const first = goals.getByRole('link', { name: 'First use works', exact: true });
      await expect(cards(page).first()).toBeInViewport();
      await goals.scrollIntoViewIfNeeded();
      await expect(goals.getByText('Goals', { exact: true }).first()).toBeInViewport({ ratio: 1 });
      await expect(first).toBeInViewport({ ratio: 1 });
      await expect(goals.getByText('No accepted result yet', { exact: false }).first()).toBeInViewport({ ratio: 1 });
      if (context === phone) {
        const deferredWorkBeforeNextPollMs = 1000;
        await page.clock.runFor(deferredWorkBeforeNextPollMs);
        expect(reads).toEqual(['first']);
      }
      const goalHref = await first.getAttribute('href');
      await first.click();
      await expect(page).toHaveURL(new RegExp(`${goalHref}$`));
      await page.goBack();
      await expect(cards(page).first()).toBeInViewport({ ratio: 1 });
      await cards(page).first().getByRole('link', { name: 'Open decision', exact: true }).click();
      // Back from a goal a phone draws its first view again, where a card opens in place and answering opens the conversation.
      if (context === phone) await cards(page).first().getByRole('button', { name: 'Answer in the conversation ↗', exact: true }).click();
      await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toContainText('Decision 1:');
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
      const request = page.getByRole('form', { name: 'New request composer', exact: true });
      await request.getByRole('textbox', { name: 'New request', exact: true }).fill('Request after returning from goals');
      await request.getByRole('button', { name: 'Send', exact: true }).click();
      // Closed, the phone's conversation returns to its first view, which keeps a request as received.
      if (context === phone) await expect(page.getByText('Request received.', { exact: true })).toBeVisible();
      else await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toContainText('Request after returning from goals');
      if (context === phone) {
        await page.goto('about:blank');
        await page.goto(`${f.origin}/agent-company/`);
        const oldDriver = page.getByRole('button', { name: /^Open (new request, )?goals and conversations$/ });
        await expect(oldDriver).toHaveCount(1);
        let release: () => void = () => {};
        const held = new Promise<void>(resolve => { release = resolve; });
        const before = reads.length;
        let boardHeld!: () => void;
        const boardIntercepted = new Promise<void>(resolve => { boardHeld = resolve; });
        await page.route('**/api/state', async route => {
          if (route.request().headers()['ac-view'] === 'board') {
            boardHeld();
            await held;
          }
          await route.continue();
        });
        const boardRequest = page.waitForRequest(r => r.url().endsWith('/api/state') && r.headers()['ac-view'] === 'board');
        await oldDriver.click();
        await expect(page.getByRole('status').filter({ hasText: 'Loading the full board…' })).toBeVisible();
        await Promise.all([boardRequest, boardIntercepted]);
        await expect.poll(() => reads.slice(before)).toEqual(['board']);
        release();
        await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
        await page.goto('about:blank');
        await page.goto(`${f.origin}/agent-company/`);
        await oldDriver.click();
        await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
        expect(await page.locator('.stage').evaluate(el => el.scrollTop)).toBe(0);
      }
    }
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
    const id = (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which scope is reserved?', options: ['A', 'B'], respondent: 'commander', affects: [], supersedes: null })).key as string;

    // A first view still on its way when the screen widens is not drawn; the full board is read next.
    const touch = await phone.newPage();
    const reads = recordState(touch);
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
    await expect.poll(() => reads.map(read => read.view).slice(0, 2)).toEqual(['first', 'board']);
    await touch.close();

    // A decision tapped while the full board is still on its way opens once the board arrives instead of being dropped.
    const tapped = await phone.newPage();
    let pass: () => void = () => {};
    const board = new Promise<void>(resolve => { pass = resolve; });
    await tapped.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] === 'board') await board;
      await route.continue();
    });
    await login(tapped, f);
    await tapped.getByRole('button', { name: 'Open goals and conversations', exact: true }).tap();
    await expect(tapped.getByRole('status').filter({ hasText: 'Loading the full board…' })).toBeVisible();
    await tapped.locator(`[data-decision="${id}"]`).getByRole('link', { name: /^(Read grounds|Open decision)/ }).tap();
    pass();
    await expect(tapped.locator(`[data-decision-target="${id}"]`).first()).toContainText('Which scope is reserved?');
    await tapped.close();
    // So does one tapped while the board is read, unasked, to check a home request whose receipt was lost.
    const apart = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const kept = await apart.newPage();
    await login(kept, f);
    await expect(kept.locator(`[data-decision="${id}"]`)).toBeVisible();
    let resume: () => void = () => {};
    const recovery = new Promise<void>(resolve => { resume = resolve; });
    await kept.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] === 'board') await recovery;
      await route.continue();
    });
    await kept.route('**/api/commands', async route => { await route.fetch(); await route.abort(); }, { times: 1 });
    const form = kept.getByRole('form', { name: 'New request composer', exact: true });
    await form.getByRole('textbox', { name: 'New request', exact: true }).fill('A request whose receipt is lost');
    await form.getByRole('button', { name: 'Send', exact: true }).tap();
    await expect(kept.getByRole('status').filter({ hasText: 'Loading the full board to recover saved drafts or check delivery.' })).toBeVisible();
    await kept.locator(`[data-decision="${id}"]`).getByRole('link', { name: /^(Read grounds|Open decision)/ }).tap();
    resume();
    await expect(kept.locator(`[data-decision-target="${id}"]`).first()).toContainText('Which scope is reserved?');
    const replayed = kept.waitForResponse(response => response.url().endsWith('/api/commands') && response.request().method() === 'POST');
    await kept.getByRole('button', { name: 'Retry saved submission', exact: true }).tap();
    expect((await replayed).ok()).toBe(true);
    expect((await f.state()).comments.filter(c => c.body === 'A request whose receipt is lost').length).toBe(1);
    await apart.close();
    // And so does one opened in place after a failed board read, once a later read brings the board.
    const third = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const failed = await third.newPage();
    await login(failed, f);
    await expect(failed.locator(`[data-decision="${id}"]`)).toBeVisible();
    let later: () => void = () => {};
    const after = new Promise<void>(resolve => { later = resolve; });
    let boards = 0;
    await failed.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] !== 'board') return route.continue();
      if (++boards === 1) return route.fulfill({ status: 503, contentType: 'application/json', body: '{}' });
      await after;
      await route.continue();
    });
    await failed.getByRole('button', { name: 'Open goals and conversations', exact: true }).tap();
    await expect(failed.getByRole('status').filter({ hasText: 'The full board could not be read' })).toBeVisible();
    await failed.locator(`[data-decision="${id}"]`).getByRole('link', { name: /^(Read grounds|Open decision)/ }).tap();
    await expect(failed.locator(`[data-decision="${id}"]`).getByRole('link', { name: /^Close/ })).toBeVisible();
    later();
    await expect(failed.locator(`[data-decision-target="${id}"]`).first()).toContainText('Which scope is reserved?');
    await third.close();
    // A search started after reading in place is what the board then shows; the decision stays behind.
    const fourth = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const searching = await fourth.newPage();
    await login(searching, f);
    await searching.locator(`[data-decision="${id}"]`).getByRole('link', { name: /^(Read grounds|Open decision)/ }).tap();
    await expect(searching.locator(`[data-decision="${id}"]`).getByRole('link', { name: /^Close/ })).toBeVisible();
    let found: () => void = () => {};
    const listed = new Promise<void>(resolve => { found = resolve; });
    await searching.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] === 'board') await listed;
      await route.continue();
    });
    await searching.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await searching.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('first use');
    found();
    await expect(searching.getByRole('region', { name: 'Matching conversations', exact: true }).getByRole('link').first()).toContainText('Make first use work');
    await expect(searching).toHaveURL(`${f.origin}/agent-company/`);
    await fourth.close();
    // Going Home after reading in place is kept when a retried board read lands meanwhile.
    const fifth = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const browsing = await fifth.newPage();
    await login(browsing, f);
    let retried: () => void = () => {};
    const retry = new Promise<void>(resolve => { retried = resolve; });
    let tries = 0;
    await browsing.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] !== 'board') return route.continue();
      if (++tries === 1) return route.fulfill({ status: 503, contentType: 'application/json', body: '{}' });
      await retry;
      await route.continue();
    });
    await browsing.getByRole('button', { name: 'Open goals and conversations', exact: true }).tap();
    await expect(browsing.getByRole('status').filter({ hasText: 'The full board could not be read' })).toBeVisible();
    await browsing.locator(`[data-decision="${id}"]`).getByRole('link', { name: /^(Read grounds|Open decision)/ }).tap();
    await expect(browsing.locator(`[data-decision="${id}"]`).getByRole('link', { name: /^Close/ })).toBeVisible();
    await browsing.getByRole('button', { name: 'Home', exact: true }).first().tap();
    retried();
    await expect(browsing.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await browsing.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
    await expect(browsing).toHaveURL(`${f.origin}/agent-company/`);
    await fifth.close();
    // With two decisions read in place, closing the second keeps the first.
    const second = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Check the second machine too', session: 'fixture-codex' })).result.thread as string;
    const next = (await f.apply('fixture-codex', { operation: 'question', thread: second, basis: (await f.thread(second)).basis, body: 'Which machine goes first?', options: ['North', 'South'], respondent: 'commander', affects: [], supersedes: null })).key as string;
    const sixth = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const both = await sixth.newPage();
    await login(both, f);
    await expect(both.locator(`[data-decision="${next}"]`)).toBeVisible();
    let arrive: () => void = () => {};
    const opening = new Promise<void>(resolve => { arrive = resolve; });
    await both.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] === 'board') await opening;
      await route.continue();
    });
    await both.getByRole('button', { name: 'Open goals and conversations', exact: true }).tap();
    const link = (decision: string, name: RegExp) => both.locator(`[data-decision="${decision}"]`).getByRole('link', { name });
    await link(id, /^(Read grounds|Open decision)/).tap();
    await link(next, /^(Read grounds|Open decision)/).tap();
    await link(next, /^Close/).tap();
    await expect(link(id, /^Close/)).toBeVisible();
    arrive();
    await expect(both.locator(`[data-decision-target="${id}"]`).first()).toContainText('Which scope is reserved?');
    await sixth.close();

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
    await other.getByRole('button', { name: 'Open goals and conversations', exact: true }).tap();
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

// A goal of a repository whose slug is 32 characters: the wait, the repository and the goal share one row at each width the commander uses.
// Beside it a decision with a long goal and a board's replacement question whose replacement note takes its own row.
test('a decision card reads its wait, a long repository and its goal on one row on a phone', async ({ browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const slug = 'installation-observations-review';
  // The pairs differ near opposite ends of the name.
  const twin = 'installation-observations-mobile';
  const red = 'service-red-release-observations';
  const web = 'service-web-release-observations';
  const long = 'First use works without my help on the second machine';
  try {
    await f.start();
    for (const name of [slug, twin, red, web]) {
      await f.apply('commander', { operation: 'repository', slug: name, remote: null, reason: 'A peer product.' });
    }
    const setup = await browser.newPage();
    await f.connect(setup);
    const first = await f.say(setup, 'Make first use work without my help.');
    await setup.close();
    await f.enroll(); await f.frame(first);
    const source = (await f.state()).comments[0].source;
    const ask = async (thread: string, body: string) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options: ['Installation only', 'Whole first use'], respondent: 'commander', affects: [], supersedes: null })).key as string;
    const goalTask = async (title: string, repository = slug) => {
      const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: (await f.thread(first)).basis, mission: null, mission_revision: null, repository, title, intent: 'Own installation failures.', source, reason: 'Interpret the original request' })).result.object as string;
      const task = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: (await f.thread(first)).basis, mission: goal, mission_revision: 1, repository, title: `Observe ${title}`, requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
      return { goal, task };
    };
    const short = await goalTask('First use works');
    const plain = await ask(short.task, 'Which scope is reserved for this observation?');
    const peer = async (name: string) => ask((await goalTask('First use works', name)).task, 'Which scope is reserved for this observation?');
    const pairs = [[plain, slug, await peer(twin), twin], [await peer(red), red, await peer(web), web]] as const;
    const longGoal = await goalTask(long);
    const longAsked = await ask(longGoal.task, 'Keep the old installer log until the repair lands?');
    await ask(first, 'Read the pages in the order of the legacy board?');
    const replacing = await ask(first, 'Read the pages top to bottom, decisions first?');
    for (const [width, height, touch] of [[390, 844, true], [844, 390, true], [1280, 800, false], [320, 640, true]] as const) {
      const context = await browser.newContext({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
      const page = await context.newPage();
      await login(page, f);
      if (width <= 390) await expect(page.getByRole('status').filter({ hasText: 'Open goals and conversations' })).toBeVisible();
      await expect(cards(page)).toHaveCount(6);
      const card = (id: string) => region(page).locator(`[data-decision="${id}"]`);
      await expect(card(replacing).locator('.facts')).toContainText('This question replaces an earlier decision.');
      const repository = card(plain).getByRole('link', { name: slug, exact: true });
      const named = card(plain).getByRole('link', { name: 'First use works', exact: true });
      await expect(named).toHaveAttribute('href', `/agent-company/${slug}/mission:${short.goal}`);
      await expect(card(longAsked).getByRole('link', { name: long, exact: true })).toHaveAttribute('href', `/agent-company/${slug}/mission:${longGoal.goal}`);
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
      // A name may clip on the link or on any box inside it; wherever it clips, it ends in an ellipsis.
      const links = await card(plain).locator('.facts a').evaluateAll(all => all.map(link => { const r = link.getBoundingClientRect(); const cut = [link, ...link.querySelectorAll('*')].find(box => box.scrollWidth > box.clientWidth); return { name: link.textContent, title: link.getAttribute('title'), width: Math.round(r.width), height: Math.round(r.height), clipped: !!cut, ellipsis: !!cut && getComputedStyle(cut).textOverflow === 'ellipsis' }; }));
      const sideways = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      console.log(JSON.stringify({ width, height, rows, links, sideways }));
      for (const [firstId, a, secondId, b] of pairs) {
        const left = card(firstId).getByRole('link', { name: a, exact: true });
        const right = card(secondId).getByRole('link', { name: b, exact: true });
        await expect(left).toHaveAttribute('href', `/agent-company/${a}`);
        await expect(right).toHaveAttribute('href', `/agent-company/${b}`);
        if (width <= 390) {
          // Compare both pairs on the same pixel grid so rounding cannot make identical labels look different.
          const mine = (await left.boundingBox())!;
          const theirs = (await right.boundingBox())!;
          expect.soft([mine.width, mine.height]).toEqual([theirs.width, theirs.height]);
          expect.soft(Number.isInteger(mine.x - theirs.x) && Number.isInteger(mine.y - theirs.y)).toBe(true);
          expect.soft((await left.screenshot()).equals(await right.screenshot()), `${width}: ${a} and ${b} read apart before a tap`).toBe(false);
        }
      }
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

test.describe('answering where the grounds are open', () => {
  const test = workspaceTest;
  async function asked(f: Fixture, grounds?: string) {
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: '설치 안내를 정리해 주세요.', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const ask = async (body: string, supersedes: string | null = null) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options: ['오늘 밤 켠다', '내일 켠다'], respondent: 'commander', affects: [], supersedes, ...(grounds ? { grounds } : {}) })).key as string;
    return { thread, ask, question: await ask('두 번째 기기를 오늘 밤 바로 쓸까요?') };
  }
  const card = (page: Page, id: string) => page.locator(`[data-decision="${id}"]`);
  const choice = (page: Page, id: string, name: string) => card(page, id).getByRole('group', { name: 'Choices' }).getByRole('button', { name, exact: true });

  test.use({ workspaceSessions: ['fixture-codex', 'fixture-claude'], viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  for (const lost of [false, true]) test(`a phone answers where the grounds are open, without the full board, and says where the answer went${lost ? ' after Retry' : ''}`, async ({ page, workspace: f }) => {
    const { thread, question } = await asked(f, '두 번째 기기는 어제부터 준비되어 있습니다.\n\n오늘 켜면 밀린 일 세 건이 바로 시작됩니다.');
    const reads = recordState(page), sent: string[] = [];
    page.on('request', r => { if (r.url().endsWith('/api/commands')) sent.push(r.postDataJSON().command.operation); });
    await f.openAuthenticated(page);
    await expect(card(page, question).getByRole('link', { name: 'Read grounds' })).toBeVisible();
    // The second tap of a double tap finds the choice there, and nothing is sent.
    expect(await page.evaluate(async id => {
      const card = document.querySelector(`[data-decision="${id}"]`)!;
      const drawn = new Promise<HTMLButtonElement>(resolve => new MutationObserver((_, observer) => { const found = card.querySelector<HTMLButtonElement>('[aria-label="Choices"] button'); if (found) { observer.disconnect(); resolve(found); } }).observe(card, { childList: true, subtree: true }));
      [...card.querySelectorAll('a')].find(a => a.textContent?.includes('Read grounds'))!.click();
      const button = await drawn; button.click(); return button.disabled;
    }, question)).toBe(false);
    await expect(card(page, question).getByRole('status')).toHaveText('The page just moved. Choose again.');
    expect(sent).toEqual([]);
    await expect(card(page, question).getByRole('status')).toBeEmpty();
    await expect(card(page, question)).toContainText('밀린 일 세 건이 바로 시작됩니다.');
    await expect(choice(page, question, '내일 켠다')).toBeEnabled();
    for (const box of await Promise.all(['오늘 밤 켠다', '내일 켠다'].map(name => choice(page, question, name).boundingBox()))) expect(box!.height).toBeGreaterThanOrEqual(44);
    // A poll that starts while the answer is on its way finds nothing to recover.
    await page.route('**/api/commands', async route => {
      const response = lost ? undefined : await route.fetch();
      await page.evaluate(() => window.dispatchEvent(new Event('online'))); await page.waitForTimeout(1000);
      await (response ? route.fulfill({ response }) : route.abort());
    }, { times: 1 });
    await (await stood(choice(page, question, '내일 켠다'))).tap();
    const receipt = page.getByRole('status').filter({ hasText: 'Answer recorded: “내일 켠다”' }), retry = page.getByRole('button', { name: 'Retry saved submission', exact: true });
    if (lost) {
      await expect(retry).toBeEnabled();
      await page.waitForTimeout(3500);
      await expect(choice(page, question, '내일 켠다')).toBeDisabled();
      // A poll that began before the retry arrives after it, and does not bring the answered card back.
      const began = Promise.withResolvers<void>(), late = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => {
        const response = await route.fetch({ headers: { ...await route.request().allHeaders(), 'if-none-match': '', 'ac-base': '' } });
        began.resolve(); await expect(receipt).toBeVisible(); await route.fulfill({ response }); late.resolve();
      }, { times: 1 });
      await began.promise; await retry.tap(); await late.promise; await page.waitForTimeout(300);
      expect(await card(page, question).count()).toBe(0);
    }
    await expect(receipt).toBeInViewport({ ratio: 1 });
    await expect(card(page, question)).toHaveCount(0);
    await expect(page.getByText('No decision is waiting for you.')).toBeVisible();
    expect(sent).toEqual(lost ? ['answer', 'answer'] : ['answer']);
    const state = await f.state();
    expect(state.comments.find(c => c.id === state.questions.find(q => q.id === question)!.answer)?.body).toBe('내일 켠다');
    expect(new Set(reads.map(r => r.view))).toEqual(new Set(['first']));
    // A reload finds nothing to recover: the answer was already confirmed here.
    await page.reload();
    await expect(page.getByText('No decision is waiting for you.')).toBeVisible();
    expect(new Set(reads.map(r => r.view))).toEqual(new Set(['first']));
    expect(await page.evaluate(() => Object.keys(localStorage).filter(key => key.startsWith('ac.pending')))).toEqual([]);
    expect((await f.state()).comments.filter(c => c.actor === 'commander' && c.thread === thread)).toHaveLength(2);
  });

  test('the recorded answer opens in its conversation, and another decision stays open to answer', async ({ page, workspace: f }) => {
    const { question } = await asked(f, Array.from({ length: 40 }, (_, n) => `근거 ${n + 1}. 두 번째 기기는 어제부터 준비되어 있습니다.`).join('\n\n'));
    await f.openAuthenticated(page);
    await card(page, question).getByRole('link', { name: 'Read grounds' }).tap();
    // Grounds longer than the screen keep the choices on it, and one control folds the card.
    await expect(card(page, question)).toContainText('근거 40.');
    await expect(choice(page, question, '오늘 밤 켠다')).toBeInViewport({ ratio: 1 });
    await expect(card(page, question).getByRole('button', { name: /grounds/ })).toHaveCount(0);
    // A finger that starts on a choice and scrolls, slowly or in a flick, moves the page and chooses nothing.
    await expect(choice(page, question, '오늘 밤 켠다')).toBeEnabled();
    const sent: string[] = [], cdp = await page.context().newCDPSession(page), stage = page.getByRole('main');
    page.on('request', r => { if (r.url().endsWith('/api/commands')) sent.push(r.url()); });
    for (const [distance, steps] of [[-300, 20], [-500, 4], [200, 10]] as const) {
      const box = (await choice(page, question, '오늘 밤 켠다').boundingBox())!, before = await stage.evaluate(el => el.scrollTop), x = box.x + box.width / 2, y = box.y + box.height / 2;
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
      for (let step = 1; step <= steps; step++) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y: y + distance * step / steps }] });
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await stage.evaluate(el => new Promise<void>(resolve => { let at = el.scrollTop, same = 0; const look = () => { same = el.scrollTop === at ? same + 1 : 0; at = el.scrollTop; if (same === 20) resolve(); else requestAnimationFrame(look); }; look(); }));
      expect(Math.sign(before - await stage.evaluate(el => el.scrollTop))).toBe(Math.sign(distance));
    }
    expect(sent).toEqual([]);
    await (await stood(choice(page, question, '오늘 밤 켠다'))).tap();
    await page.getByRole('button', { name: 'Open it ↗', exact: true }).tap();
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await expect(pane).toContainText('Response recorded');
    await expect(pane.locator('.message.human').last()).toContainText('오늘 밤 켠다');
  });

  const long = Array.from({ length: 30 }, (_, n) => `근거 ${n + 1}. 두 번째 기기는 어제부터 준비되어 있습니다.`).join('\n\n');
  const middle = async (button: Locator) => { const box = (await button.boundingBox())!; return [box.x + 30, box.y + box.height / 2] as const; };
  const under = (page: Page, at: readonly [number, number]) => page.evaluate(([x, y]) => { const button = document.elementFromPoint(x, y)?.closest('button'); return button?.closest('[data-decision], [data-decision-target]') ? button.textContent : null; }, at);
  const answersOf = (page: Page) => { const sent: string[] = []; page.on('request', r => { if (r.url().endsWith('/api/commands')) sent.push(r.postDataJSON().command.question); }); return sent; };

  test('the choices stay ready and keep the focus while another conversation goes on, and an assistive press counts', async ({ page, workspace: f }) => {
    const { thread, question } = await asked(f), sent = answersOf(page);
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: '오래된 기록을 정리해 주세요.', session: 'fixture-codex' })).result.thread as string;
    await f.openAuthenticated(page, `/agent-company/other/${thread}`);
    const first = await stood(page.locator(`[data-decision-target="${question}"]`).getByRole('button', { name: '오늘 밤 켠다', exact: true }));
    await first.focus();
    await first.evaluate((button: HTMLButtonElement) => new MutationObserver(() => { if (button.disabled) document.body.dataset.off = 'yes'; }).observe(button, { attributes: true }));
    const reads = recordState(page);
    for (let n = 0; n < 3; n++) {
      const seen = reads.length;
      await f.apply('fixture-codex', { operation: 'comment', thread: other, body: `다른 대화의 새 소식 ${n}` });
      await expect.poll(() => reads.slice(seen).some(read => read.status === 200), { timeout: 15000 }).toBe(true);
    }
    await expect(page.locator('body')).not.toHaveAttribute('data-off');
    await expect(first).toBeFocused();
    await first.dispatchEvent('click', { detail: 1 });
    await expect.poll(() => sent).toEqual([question]);
  });

  for (const key of ['Enter', 'Space']) test(`${key} answers with the choice that holds the focus`, async ({ page, workspace: f }) => {
    const { question } = await asked(f), sent = answersOf(page);
    await f.openAuthenticated(page);
    await card(page, question).getByRole('link', { name: 'Open decision' }).tap();
    await choice(page, question, '내일 켠다').focus();
    await page.keyboard.press(key);
    await expect.poll(() => sent).toEqual([question]);
    await expect(page.getByRole('status').filter({ hasText: 'Answer recorded: “내일 켠다”' })).toBeVisible();
  });

  test('Enter held while a question is replaced answers neither the old nor the new one', async ({ page, workspace: f }) => {
    const { thread, question, ask } = await asked(f), sent = answersOf(page);
    await f.openAuthenticated(page, `/agent-company/other/${thread}`);
    const target = (id: string) => page.locator(`[data-decision-target="${id}"]`).getByRole('button', { name: '오늘 밤 켠다', exact: true });
    await (await stood(target(question))).focus();
    const next = await ask('저장된 기록을 모두 지울까요?', question);
    await expect(target(next)).toBeVisible();
    for (let n = 0; n < 5; n++) await page.keyboard.down('Enter');
    await page.keyboard.up('Enter');
    await page.waitForTimeout(700);
    expect(sent).toEqual([]);
    expect((await f.state()).questions.map(q => q.answer ?? null)).toEqual([null, null]);
    await expect(target(next)).toBeEnabled();
  });

  test('nothing covers the choices of long grounds at any place of the page', async ({ page, workspace: f }) => {
    const { question } = await asked(f, long);
    await f.openAuthenticated(page);
    await card(page, question).getByRole('link', { name: 'Read grounds' }).tap();
    await expect(card(page, question)).toContainText('근거 30.');
    for (const top of [0, 200, 600, 5000]) {
      await page.getByRole('main').evaluate((el, to) => { el.scrollTop = to; }, top);
      for (const name of ['오늘 밤 켠다', '내일 켠다']) await expect.poll(async () => under(page, await middle(choice(page, question, name))), `${name} at ${top}`).toBe(name);
    }
  });

  for (const how of ['answered here', 'answered elsewhere']) test(`a tap that lands as the decision above is ${how} does not answer the one that takes its place`, async ({ page, workspace: f }) => {
    const { thread, question: first } = await asked(f, long);
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: '오래된 기록을 정리해 주세요.', session: 'fixture-codex' })).result.thread as string;
    const next = (await f.apply('fixture-codex', { operation: 'question', thread: other, basis: (await f.thread(other)).basis, body: '오래된 기록을 지울까요?', options: ['모두 지운다', '그대로 둔다'], respondent: 'commander', grounds: long, affects: [], supersedes: null })).key as string;
    const sent = answersOf(page);
    await f.openAuthenticated(page);
    for (const id of [first, next]) await card(page, id).getByRole('link', { name: 'Read grounds' }).tap();
    await page.getByRole('main').evaluate(el => { el.scrollTop = 0; });
    const at = await middle(await stood(choice(page, first, '오늘 밤 켠다')));
    const landed = page.evaluate(async ([[x, y], id]) => {
      while (document.querySelector(`[data-decision="${id}"]`) || !document.elementFromPoint(x, y)?.closest('[aria-label="Choices"] button')) await new Promise(requestAnimationFrame);
      return document.elementFromPoint(x, y)!.textContent;
    }, [at, first] as const);
    if (how === 'answered here') await page.touchscreen.tap(...at);
    else await f.apply('commander', { operation: 'answer', thread, question: first, basis: (await f.state()).questions.find(q => q.id === first)!.response_basis, body: '내일 켠다' });
    expect(await landed).toBe('모두 지운다');
    await page.touchscreen.tap(...at);
    await expect(card(page, next).getByRole('status')).toHaveText('The page just moved. Choose again.');
    expect(sent).toEqual(how === 'answered here' ? [first] : []);
    expect((await f.state()).questions.find(q => q.id === next)!.answer ?? null).toBeNull();
    await page.touchscreen.tap(...await middle(await stood(choice(page, next, '모두 지운다'))));
    await expect.poll(() => sent.at(-1)).toBe(next);
  });

  test('a question that takes the place of another in its conversation is not answered by a tap on its way', async ({ page, workspace: f }) => {
    const { thread, ask } = await asked(f), sent = answersOf(page);
    for (let n = 0; n < 6; n++) await f.apply('fixture-codex', { operation: 'comment', thread, body: `진행 보고 ${n}. ${'기록을 살펴보았습니다. '.repeat(12)}` });
    const last = (await f.state()).questions[0].id, question = await ask('두 번째 기기를 내일 쓸까요?', last);
    await f.openAuthenticated(page, `/agent-company/other/${thread}`);
    const target = (id: string) => page.locator(`[data-decision-target="${id}"]`).getByRole('button', { name: '오늘 밤 켠다', exact: true });
    await page.locator('.pane-body').evaluate(el => { el.scrollTop = el.scrollHeight; });
    const at = await middle(await stood(target(question)));
    const landed = page.evaluate(async ([[x, y], old]) => {
      const found = () => document.elementFromPoint(x, y)?.closest('.options button')?.closest('[data-decision-target]')?.getAttribute('data-decision-target');
      while (!found() || found() === old) await new Promise(requestAnimationFrame);
      return found();
    }, [at, question] as const);
    const next = await ask('저장된 기록을 모두 지울까요?', question);
    expect(await landed).toBe(next);
    await page.touchscreen.tap(...at);
    await expect(page.locator(`[data-decision-target="${next}"]`).getByRole('status')).toHaveText('The page just moved. Choose again.');
    expect(sent).toEqual([]);
    expect((await f.state()).questions.find(q => q.id === next)!.answer ?? null).toBeNull();
    await (await stood(target(next))).tap();
    await expect.poll(() => sent).toEqual([next]);
  });

  test('a choice on a question that was replaced meanwhile records nothing and says so', async ({ page, workspace: f }) => {
    const { question, ask } = await asked(f);
    await f.openAuthenticated(page);
    await card(page, question).getByRole('link', { name: 'Open decision' }).tap();
    await expect(choice(page, question, '오늘 밤 켠다')).toBeEnabled();
    let release: () => void = () => {};
    const held = new Promise<void>(resolve => { release = resolve; });
    await page.route('**/api/state', async route => { await held; await route.fallback(); });
    const next = await ask('두 번째 기기를 다음 주에 쓸까요?', question);
    const refused = page.waitForResponse(r => r.url().endsWith('/api/commands') && r.status() === 409);
    await (await stood(choice(page, question, '오늘 밤 켠다'))).tap();
    await refused; release();
    await expect(card(page, next)).toBeVisible();
    await expect(card(page, question)).toHaveCount(0);
    await expect(page.locator('.notice')).toBeVisible();
    await expect(page.getByText('Answer recorded')).toHaveCount(0);
    expect((await f.state()).questions.find(q => q.id === question)?.answer ?? null).toBeNull();
  });

  test('words saved for a decision are read in its conversation before anything is chosen', async ({ page, workspace: f }) => {
    const { question } = await asked(f);
    await f.openAuthenticated(page, '/agent-company/', { [`ac.answer.${question}`]: '전력부터 확인하고' });
    await card(page, question).getByRole('link', { name: 'Open decision' }).tap();
    await expect(card(page, question).getByRole('list', { name: 'Choices' })).toContainText('오늘 밤 켠다');
    await expect(card(page, question).getByRole('button', { name: '오늘 밤 켠다', exact: true })).toHaveCount(0);
    await card(page, question).getByRole('button', { name: 'Answer in the conversation ↗', exact: true }).tap();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('textbox', { name: 'Your answer', exact: true })).toHaveValue('전력부터 확인하고');
  });

  test('a choice waits for an image that did not reach the workspace', async ({ page, workspace: f }) => {
    const { question } = await asked(f);
    await f.openAuthenticated(page, '/agent-company/', { [`ac.answer.held.commander.${question}`]: JSON.stringify({ lost: 'An image did not reach the workspace. Attach it again.' }) });
    await card(page, question).getByRole('link', { name: 'Open decision' }).tap();
    await expect(card(page, question)).toContainText('An image did not reach the workspace. Attach it again.');
    await expect(card(page, question).getByRole('button', { name: '오늘 밤 켠다', exact: true })).toHaveCount(0);
    await card(page, question).getByRole('button', { name: 'Answer in the conversation ↗', exact: true }).tap();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('An image did not reach the workspace. Attach it again.');
  });

  test('words saved in another tab while the card is open are kept from being skipped by a choice', async ({ page, workspace: f }) => {
    const { question } = await asked(f), sent: string[] = [];
    page.on('request', r => { if (r.url().endsWith('/api/commands')) sent.push(r.url()); });
    await f.openAuthenticated(page);
    await card(page, question).getByRole('link', { name: 'Open decision' }).tap();
    await expect(choice(page, question, '오늘 밤 켠다')).toBeEnabled();
    await page.evaluate(id => localStorage.setItem(`ac.answer.${id}`, '전력부터 확인하고'), question);
    await (await stood(choice(page, question, '오늘 밤 켠다'))).tap();
    await expect(card(page, question)).toContainText('Your saved answer is waiting in the conversation.');
    expect(sent).toEqual([]);
  });
});
