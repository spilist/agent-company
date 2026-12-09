import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

const SIZES = [[390, 664], [1280, 800]] as const;
const region = (page: Page) => page.getByRole('region', { name: 'Decisions waiting for you', exact: true });
const cards = (page: Page) => region(page).locator('[data-decision]');

test('level 0 starts with the decisions waiting for the commander, and an answer given there leaves the list and stays in its conversation', async ({ page, browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const touch = await phone.newPage();
  const ask = async (thread: string, body: string, options: string[], respondent = 'commander') => (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body, options, respondent, affects: [], supersedes: null })).key as string;
  // The same state at a short phone, a desktop and a tall phone with touch.
  async function shots(name: string, count: number) {
    for (const view of [page, touch]) await expect(cards(view)).toHaveCount(count);
    for (const [width, height] of SIZES) { await page.setViewportSize({ width, height }); await page.evaluate(() => scrollTo(0, 0)); await page.screenshot({ path: info.outputPath(`decisions-${name}-${width}x${height}.png`) }); }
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
    await expect(region(page)).toContainText('No decision is waiting for you.');
    expect((await region(page).boundingBox())!.height).toBeLessThan(40);
    const top = await page.evaluate(() => [...document.querySelectorAll('main.workspace > section')].map(s => s.getAttribute('aria-label')));
    expect(top.slice(0, 2)).toEqual(['Decisions waiting for you', 'Goals and commitments']);
    await expect(page.getByRole('button', { name: /Needs me/ })).toHaveCount(0);
    await shots('none', 0);

    const one = await ask(first, 'Which scope is reserved for this observation?', ['Installation only', 'Whole first use']);
    const card = cards(page).first();
    await expect(card.getByText('Which scope is reserved for this observation?', { exact: true })).toBeVisible();
    await expect(card.locator('time')).toHaveText(/^Waiting \d+m$/);
    await expect(card.getByText('Board Main')).toBeVisible();
    await expect(card.locator('a.grounds')).toHaveAttribute('href', `/agent-company/main/${first}`);
    await expect(region(page)).toContainText('1 waiting for you');
    await shots('one', 1);

    const two = await ask(task, '릴리스 노트에 내부 리팩터링도 적습니까, 아니면 사용자가 보는 변화만 적습니까?', []);
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Keep the installer log?', session: 'fixture-codex' })).result.thread as string;
    const three = await ask(other, 'Keep the installer log after a successful run?', ['Keep for a week', 'Keep the last three', 'Delete at once']);
    const elsewhere = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'A matter for the other session', session: 'fixture-codex' })).result.thread as string;
    await ask(elsewhere, 'A question for another respondent', ['Yes', 'No'], 'fixture-claude');
    // A reported result the commander judges needs them without a question, and is listed beside the decisions.
    const judged = (await f.apply('fixture-codex', { operation: 'open', title: 'Human review result', body: 'Deliver the human review result', requirements: 'Inspect the actual result.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
    const take = await f.apply('fixture-codex', { operation: 'take', task: judged, expected: f.thread(judged).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: judged, expected: f.thread(judged).basis.task!.expected, sortie: take.result.key, summary: 'Ready for the commander.', evidence: [{ reference: 'browser fixture', observation: 'Delivered result awaiting assessment.' }] });
    expect(f.show().decisions!).toEqual([{ question: one, thread: first, goal: null }, { question: two, thread: task, goal: goal.result.object }, { question: three, thread: other, goal: null }]);
    await expect(cards(page)).toHaveCount(3);
    expect(await cards(page).evaluateAll(all => all.map(card => card.getAttribute('data-decision')))).toEqual([one, two, three]);
    await expect(cards(page).nth(1).getByText('Goal First use works')).toBeVisible();
    await expect(region(page).getByText('A question for another respondent')).toHaveCount(0);
    const also = region(page).locator('[data-also]');
    await expect(also).toHaveAttribute('data-also', judged);
    await expect(also).toContainText('Your assessment');
    await expect(region(page)).toContainText('4 waiting for you');
    await shots('several', 3);

    // Every control of a card is a touch target on the phone, and a tap answers.
    const targets = await cards(touch).first().locator('button, a').evaluateAll(all => all.map(control => control.getBoundingClientRect().height));
    expect(Math.min(...targets)).toBeGreaterThanOrEqual(44);
    const log = cards(touch).filter({ hasText: 'Keep the installer log after a successful run?' });
    await log.getByRole('button', { name: 'Keep the last three', exact: true }).tap();
    await expect(log).toHaveCount(0);
    await expect(cards(page).filter({ hasText: 'Keep the installer log after a successful run?' })).toHaveCount(0);
    const answered = f.show();
    const answer = answered.comments.find(c => c.id === answered.questions.find(q => q.id === three)!.answer)!;
    expect([answer.thread, answer.actor, answer.body]).toEqual([other, 'commander', 'Keep the last three']);

    // A written answer leaves from the card too, and the card's link opens the conversation that now holds it.
    const scope = cards(page).filter({ hasText: 'Which scope is reserved for this observation?' });
    await scope.getByLabel('Your answer', { exact: true }).fill('Only the installer, until the proxy case is understood.');
    await scope.getByRole('button', { name: 'Send answer ↗', exact: true }).click();
    await expect(scope).toHaveCount(0);
    expect(f.show().comments.at(-1)!.body).toBe('Only the installer, until the proxy case is understood.');
    expect(f.show().comments.at(-1)!.thread).toBe(first);

    // The card's link is the address of its post-it; new input there makes the question stale, and a stale question is not a decision.
    await cards(page).first().locator('a.grounds').click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    expect(new URL(page.url()).pathname).toBe(`/agent-company/task:${task}/${task}`);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await f.apply('commander', { operation: 'comment', thread: task, body: 'The premise changed.' });
    await expect(cards(page)).toHaveCount(0);
    expect(f.show().questions.find(q => q.id === two)!.state).toBe('stale');
    await expect(region(page)).toContainText('1 waiting for you');
    await expect(also).toHaveCount(1);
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
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      await page.screenshot({ path: info.outputPath(`atlas-decisions-${width}.png`), fullPage: true });
    }
  } finally { await f.close(); }
});
