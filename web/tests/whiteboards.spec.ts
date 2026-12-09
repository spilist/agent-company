import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64');

/** A goal with two tasks, the second with numbered conditions, and a conversation about each, beside one about nothing. */
async function company(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll();
  const source = f.show().comments[0].source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: f.thread(thread).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object;
  const work = (title: string, requirements: string) => f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission: goal, mission_revision: 1, title, requirements, consumer: 'fixture-claude', session: null });
  const first = (await work('Observe the journey', '1. The failed caller is kept.\n2. The cause is named.')).result.object;
  const second = (await work('Repair the cause', 'The repair is verified.')).result.object;
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  return { thread, goal, first, second };
}

test('level 0 draws a whiteboard for each goal with its conversations inside, and each condition as one square', async ({ page }) => {
  const f = new Fixture(); f.commanderLogin = undefined;
  try {
    await f.start();
    const { goal, first, second, thread } = await company(f, page);
    await expect(page.getByRole('heading', { name: 'Conversations', exact: true })).toHaveCount(0);
    for (const name of ['Overview', 'Working']) await expect(page.getByRole('button', { name, exact: true })).toHaveCount(0);
    const plot = page.locator(`[data-board="mission:${goal}"]`);
    await expect(plot.getByRole('link', { name: 'First use works', exact: true })).toBeVisible();
    await expect(plot.locator('[data-thread]')).toHaveCount(2);
    for (const task of [first, second]) await expect(plot.locator(`[data-thread="${f.show().threads.find(t => t.target.kind === 'task' && t.target.id === task)!.id}"]`)).toHaveCount(1);
    await expect(plot.locator('[data-square="unmet"]')).toHaveCount(3);
    await expect(plot).not.toContainText(/of \d+ met/);
    await expect(page.locator('[data-board="other"] [data-thread]')).toHaveCount(1);
    await expect(page.locator('[data-board="other"] [data-thread]')).toHaveAttribute('data-thread', thread);
    await expect(page.locator('[data-board="other"]')).toContainText('have no area yet');
    for (const area of ['The board', "The company's work"]) await expect(page.locator('[data-kind="area"]', { hasText: area })).toHaveCount(1);
    const onBoards = await page.locator('.plot [data-thread]').evaluateAll(all => all.map(el => el.getAttribute('data-thread')));
    expect(new Set(onBoards).size, 'a conversation is on one board only').toBe(onBoards.length);
  } finally { await f.close(); }
});

test('a whiteboard zooms in at its own address with its conditions and work, a conversation opens over it, and back climbs one level at a time', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const { goal, first } = await company(f, page);
    const root = `${f.origin}/agent-company/`;
    await page.getByRole('link', { name: 'First use works', exact: true }).click();
    await expect(page).toHaveURL(`${root}mission:${goal}`);
    await expect(page.getByRole('heading', { level: 1, name: 'First use works' })).toBeVisible();
    await expect(page.locator('.conds li')).toHaveCount(3);
    await expect(page.locator('.conds li').nth(1)).toContainText('The cause is named.');
    await expect(page.locator('.doing').first()).toContainText('Observe the journey');
    await expect(page.getByRole('button', { name: /^Open conversation:/ }).first()).toBeVisible();
    const thread = f.show().threads.find(t => t.target.kind === 'task' && t.target.id === first)!.id;
    await page.locator(`article[data-thread="${thread}"] .note-content`).click();
    await expect(page).toHaveURL(`${root}mission:${goal}/${thread}`);
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    await page.goBack();
    await expect(page).toHaveURL(`${root}mission:${goal}`);
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toHaveCount(0);
    await page.goBack();
    await expect(page).toHaveURL(root);
    await expect(page.locator('[data-board]').first()).toBeVisible();
    await page.goForward();
    await expect(page).toHaveURL(`${root}mission:${goal}`);
    await page.goForward();
    await expect(page).toHaveURL(`${root}mission:${goal}/${thread}`);
    await page.reload();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await page.getByRole('link', { name: '← Company', exact: true }).click();
    await expect(page).toHaveURL(root);
    await page.getByRole('link', { name: 'First use works', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Overview', exact: true })).toHaveCount(0);
    expect(await page.locator('.goal, details summary').count(), 'a goal no longer unfolds in place').toBe(0);
  } finally { await f.close(); }
});

test('whiteboards use the width of a wide screen in several columns and stand in one column on a phone', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await company(f, page);
    const columns = () => page.locator('.plot').evaluateAll(all => new Set(all.map(el => Math.round(el.getBoundingClientRect().left))).size);
    await page.setViewportSize({ width: 1280, height: 800 });
    expect(await columns()).toBeGreaterThanOrEqual(3);
    await page.setViewportSize({ width: 1920, height: 1080 });
    expect(await columns()).toBeGreaterThanOrEqual(4);
    await page.setViewportSize({ width: 390, height: 844 });
    expect(await columns()).toBe(1);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    for (const title of await page.locator('.plot h2 a').all()) expect(await title.evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
  } finally { await f.close(); }
});

test('a decision is answered with a pasted image from its conversation in one go', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Which of these looks right?'); await f.enroll();
    const asked = await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: 'Does this screen look right?', options: [], respondent: 'commander', affects: [], supersedes: null });
    const card = page.locator(`[data-decision="${asked.key}"]`);
    await expect(card).toBeVisible();
    await card.getByRole('link', { name: 'Answer in the conversation ↗', exact: true }).click();
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await pane.getByLabel('Attach images to the answer').setInputFiles({ name: 'screen.png', mimeType: 'image/png', buffer: png });
    await expect(pane.getByRole('button', { name: 'Remove attached image' })).toBeVisible();
    await pane.getByRole('textbox', { name: 'Your answer', exact: true }).fill('This one.');
    await pane.getByRole('button', { name: 'Send answer ↗', exact: true }).click();
    await expect(card).toHaveCount(0);
    const answer = f.show().comments.at(-1)!;
    expect([answer.actor, answer.body, answer.images.length]).toEqual(['commander', 'This one.', 1]);
    await expect(pane.getByAltText('Attached to this message')).toBeVisible();
  } finally { await f.close(); }
});
