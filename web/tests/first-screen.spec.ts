import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

/** One open goal with two tasks (guard: the second) and a conversation, matching whiteboards.spec.ts. */
async function company(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll();
  const source = f.show().comments[0].source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: f.thread(thread).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object;
  const work = (title: string, requirements: string) => f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission: goal, mission_revision: 1, title, requirements, consumer: 'fixture-claude', session: null });
  await work('Observe the journey', '1. The failed caller is kept.\n2. The cause is named.');
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
}

const order = async (page: Page) => page.evaluate(() => {
  const pick = (sel: string) => document.querySelector(`main ${sel}`);
  const seq = [pick('form[aria-label="New request composer"]'), pick('[aria-label="Decisions waiting for you"]'), pick('[aria-label="Goals"]'), pick('[aria-label="Waiting"]'), pick('[aria-label="Open promises"]'), pick('[aria-label="Whiteboards"]')];
  const ordered = seq.filter(Boolean) as HTMLElement[];
  return ordered.length >= 4 && ordered.every((el, i, all) => i === 0 || (all[i - 1].compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING));
});

test('level 0 is ordered: new request, decisions, goals, waiting, promises, boards', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start();
    await company(f, page);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('main').getByRole('region', { name: 'Goals', exact: true })).toBeVisible();
    await expect(page.locator('main').getByRole('region', { name: 'Waiting', exact: true })).toBeVisible();
    expect(await order(page), 'sections follow the work order').toBe(true);
  } finally { await f.close(); }
});

test('a new request can be written at level 0 and the sent conversation opens', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    await expect(page.getByRole('form', { name: 'New request composer', exact: true })).toBeVisible();
    const form = page.getByRole('form', { name: 'New request composer', exact: true });
    await form.getByRole('textbox', { name: 'New request', exact: true }).fill('A new request at level 0.');
    await form.getByRole('button', { name: /^Send/, exact: false }).click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    await expect(page.locator('.pane-body').getByText('A new request at level 0.')).toBeVisible();
  } finally { await f.close(); }
});

test('goals show squares and standing words with no tap; waiting lists decisions and owed replies', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start();
    await company(f, page);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('main').getByRole('region', { name: 'Goals', exact: true })).toBeVisible();
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    await expect(goals).toContainText('First use works');
    await expect(goals.locator('[data-square]')).not.toHaveCount(0);
    await expect(goals).toContainText('Observe the journey');
    // A question makes a decision and a Waiting row with an age.
    const thread = f.show().threads[0].id;
    await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: 'Which action first?', options: ['Observe', 'Repair'], respondent: 'commander', affects: [], supersedes: null, grounds: 'Grounds for the choice.' });
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('main').getByRole('region', { name: 'Waiting', exact: true })).toContainText('Commander to decide');
    await expect(page.locator('main').getByRole('region', { name: 'Waiting', exact: true })).toContainText('Waiting');
    await expect(page.locator('[data-decision]')).not.toHaveCount(0);
  } finally { await f.close(); }
});

test('toolbar labels are readable and Home returns to level 0 from any view', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const toolbar = page.getByRole('toolbar', { name: 'Views', exact: true });
    await expect(toolbar.locator('.tab-label').first()).toContainText('Home');
    const labels = await toolbar.locator('.tab-label').evaluateAll(els => els.map(el => el.textContent?.trim()));
    expect(labels).toContain('Home'); expect(labels).toContain('Boards'); expect(labels).toContain('Recent');
    expect(labels).toContain('Links'); expect(labels).toContain('Settings'); expect(labels).toContain('Collapse');
    // Links then Home: the first screen comes back in one tap.
    await toolbar.getByRole('button', { name: 'Main links', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Main links', exact: true })).toBeVisible();
    await toolbar.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(page.getByRole('form', { name: 'New request composer', exact: true })).toBeVisible();
  } finally { await f.close(); }
});

test('toolbar labels fit the narrow phone rail', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const overflow = await page.getByRole('toolbar', { name: 'Views', exact: true }).locator('button').evaluateAll(els =>
      els.map(el => {
        const b = el.getBoundingClientRect(); const label = el.querySelector('.tab-label');
        return label ? { name: (label.textContent ?? '').trim(), fits: label.scrollWidth <= b.width + 1 && label.getBoundingClientRect().right <= b.right + 1 } : null;
      }).filter(Boolean));
    for (const entry of overflow as { name: string; fits: boolean }[]) expect(entry.fits, `label ${entry.name} fits the rail`).toBe(true);
  } finally { await context.close(); await f.close(); }
});

test('Home stays in place across terminal-mode switches and is tappable from a conversation', async ({ browser }) => {
  test.setTimeout(60000);
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const home = page.getByRole('button', { name: 'Home', exact: true });
    await expect(home).toBeVisible();
    const before = (await home.boundingBox())!;
    const terminal = page.getByRole('button', { name: 'Show terminal sessions', exact: true });
    if (await terminal.isVisible()) {
      await terminal.click();
      const during = (await home.boundingBox())!;
      expect(Math.abs(during.y - before.y)).toBeLessThanOrEqual(1);
      expect(Math.abs(during.x - before.x)).toBeLessThanOrEqual(1);
      await page.getByRole('button', { name: 'Show whiteboards', exact: true }).click();
      const after = (await home.boundingBox())!;
      expect(Math.abs(after.y - before.y)).toBeLessThanOrEqual(1);
    }
    // Home is visible and tappable while a conversation covers the rail.
    await f.say(page, 'Open a conversation for Home.');
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    const paneHome = page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Home', exact: true });
    await expect(paneHome).toBeVisible();
    await paneHome.tap();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeHidden();
    await expect(page.getByRole('form', { name: 'New request composer', exact: true })).toBeVisible();
  } finally { await context.close(); await f.close(); }
});

test('desktop collapsed sidebar still shows decisions in the stage', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    await expect(page.locator('main [data-decision], [data-decision]')).toHaveCount(0);
    await page.getByRole('button', { name: 'Collapse the sidebar', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Expand the sidebar', exact: true })).toBeVisible();
    // Even collapsed, the stage renders the decisions section (possibly empty).
    await expect(page.getByRole('region', { name: 'Decisions waiting for you', exact: true })).toBeVisible();
    await expect(page.locator('nav.side [data-decision]')).toHaveCount(0);
  } finally { await f.close(); }
});
