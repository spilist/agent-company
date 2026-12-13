import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

async function company(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll();
  const source = f.show().comments[0].source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: f.thread(thread).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object;
  const work = (title: string, requirements: string) => f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission: goal, mission_revision: 1, title, requirements, consumer: 'fixture-claude', session: null });
  await work('Observe the journey', '1. The failed caller is kept.\n2. The cause is named.');
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  return work;
}

async function submitReport(f: Fixture, work: Awaited<ReturnType<typeof company>>) {
  const reported = (await work('Waiting for review', 'Order.')).result.object as string;
  const take = await f.apply('fixture-codex', { operation: 'take', task: reported, expected: f.thread(reported).basis.task!.expected });
  await f.apply('fixture-codex', { operation: 'report', task: reported, expected: f.thread(reported).basis.task!.expected, sortie: take.result.key, summary: 'Ready.', evidence: [{ reference: 'browser fixture', observation: 'Delivered.' }] });
}

async function checkStack(page: Page, atlas = false) {
  const stack = page.locator(atlas ? '[data-area="stack"] .board-stack' : 'main.workspace');
  for (const selector of ['.composer .text', '[data-decision]', '[data-goal]', ...(atlas ? ['.waiting .row', '[data-owed]'] : [])]) {
    await expect(stack.locator(selector).first()).toBeVisible();
  }
  const layout = await stack.evaluate(root => {
    const style = getComputedStyle(root);
    const left = root.getBoundingClientRect().left + parseFloat(style.paddingLeft);
    const right = root.getBoundingClientRect().left + root.clientWidth - parseFloat(style.paddingRight);
    const canvas = getComputedStyle(document.body).backgroundColor;
    const sample = document.createElement('span');
    sample.style.background = 'var(--row)';
    root.append(sample);
    const card = getComputedStyle(sample).backgroundColor;
    sample.remove();
    const errors: string[] = [];
    if (Math.abs(root.getBoundingClientRect().right - root.parentElement!.getBoundingClientRect().right) > 1) errors.push('unused space outside the stack');
    if (style.backgroundColor !== canvas) errors.push('stage background');
    const peers = root.querySelectorAll('.composer, .composer .text, .composer .row, .board-section, .section-title, [data-decision], [data-goal], .waiting .row, [data-owed], .also, .changed');
    // Goals may share the width in columns: each card stays inside the edges, and together they reach both.
    const goals = [...root.querySelectorAll('[data-goal]')].map(el => el.getBoundingClientRect());
    if (goals.length && (Math.abs(Math.min(...goals.map(r => r.left)) - left) > 1 || Math.abs(Math.max(...goals.map(r => r.right)) - right) > 1)) errors.push(`goal columns ${Math.min(...goals.map(r => r.left))}–${Math.max(...goals.map(r => r.right))}, expected ${left}–${right}`);
    for (const el of peers) {
      const rect = el.getBoundingClientRect();
      const outside = el.matches('[data-goal]') ? rect.left < left - 1 || rect.right > right + 1 : Math.abs(rect.left - left) > 1 || Math.abs(rect.right - right) > 1;
      if (outside) errors.push(`${el.className} edges ${rect.left}–${rect.right}, expected ${left}–${right}`);
      const paint = getComputedStyle(el);
      if (el.matches('[data-decision], [data-goal], [data-owed]')) {
        if (paint.backgroundColor !== card) errors.push(`${el.className} card background`);
      } else if (!el.matches('.changed') && ![canvas, 'rgba(0, 0, 0, 0)'].includes(paint.backgroundColor)) {
        errors.push(`${el.className} canvas background`);
      }
      if (paint.backgroundImage !== 'none') errors.push(`${el.className} background image`);
    }
    return { width: right - left, overflow: root.scrollWidth - root.clientWidth, errors };
  });
  if (page.viewportSize()!.width >= 1280) expect(layout.width).toBeGreaterThan(720);
  expect(layout.overflow).toBe(0);
  expect(layout.errors).toEqual([]);
}

test('the first screen in the atlas shares edges and surfaces at phone and desktop widths', async ({ browser }, info) => {
  const f = new Fixture();
  try {
    await f.start();
    for (const width of [390, 1280]) {
      const page = await browser.newPage({ viewport: { width, height: width === 390 ? 844 : 800 }, hasTouch: width === 390 });
      for (const theme of ['light', 'dark']) {
        await page.goto(`${f.origin}/agent-company/design/?only=stack&capture=1&theme=${theme}`);
        await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
        await checkStack(page, true);
        await page.screenshot({ path: info.outputPath(`stack-${width}-${theme}.png`), fullPage: true });
        const form = page.getByRole('form', { name: 'New request composer' });
        await expect(form.getByRole('button', { name: /keyboard/i })).toHaveCount(0);
        if (width === 390) {
          await form.locator('.text').tap();
          await expect(form.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible();
          await expect(form).toHaveCSS('position', 'fixed');
          await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
          await expect(form).toHaveCSS('background-color', await page.locator('body').evaluate(el => getComputedStyle(el).backgroundColor));
        }
      }
      await page.close();
    }
  } finally { await f.close(); }
});

const order = async (page: Page) => page.evaluate(() => {
  const pick = (sel: string) => document.querySelector(`main ${sel}`);
  const seq = [pick('form[aria-label="New request composer"]'), pick('[aria-label="Decisions waiting for you"]'), pick('[aria-label="Goals"]'), pick('[aria-label="Waiting"]'), pick('[aria-label="Open promises"]'), pick('[aria-label="Whiteboards"]')];
  const ordered = seq.filter(Boolean) as HTMLElement[];
  return ordered.length >= 4 && ordered.every((el, i, all) => i === 0 || (all[i - 1].compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING));
});

test('level 0 is ordered: new request, decisions, goals, waiting, promises, boards', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    await submitReport(f, await company(f, page));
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

test('goals show squares and standing words with no tap; decisions live in Decisions, not Waiting', async ({ page }) => {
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
    // A question makes a decision card; Waiting must not repeat it.
    const thread = f.show().threads[0].id;
    await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: 'Which action first?\n\n- Review the installation log\n- Check the path\n- Keep evidence\n- Contact the owner', options: ['Observe', 'Repair'], respondent: 'commander', affects: [], supersedes: null, grounds: 'Grounds for the choice.' });
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('[data-decision]')).not.toHaveCount(0);
    await expect(page.locator('main').getByRole('region', { name: 'Decisions waiting for you', exact: true })).toContainText('Which action first?');
    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 800 });
      await checkStack(page);
      const preview = page.locator('[data-decision] .ask').first();
      expect(await preview.evaluate(el => el.getBoundingClientRect().height / parseFloat(getComputedStyle(el).lineHeight))).toBeLessThanOrEqual(3);
      await page.locator('[data-decision] .grounds').first().click();
      const detail = page.locator('[data-decision-target]').first();
      await expect(detail.locator('.body-html').first()).toContainText('Contact the owner');
      await expect(detail.locator('textarea').first()).toHaveCSS('background-color', await page.locator('body').evaluate(el => getComputedStyle(el).backgroundColor));
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    }
    // No genuine wait exists in this fixture, so Waiting must be hidden entirely.
    await expect(page.locator('main').getByRole('region', { name: 'Waiting', exact: true })).toHaveCount(0);
    // Ready work is general status in Goals, not a wait.
    await expect(goals).toContainText('Observe the journey');
  } finally { await f.close(); }
});

test('waiting lists only genuine waits with the person who can move them; running work stays in Goals', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    await company(f, page);
    const goalId = f.show().goals[0].mission;
    // Create three kinds of work beside the ready one: running, reported, waiting.
    const make = async (title: string) => {
      const thread = f.show().threads[0].id;
      return (await f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission: goalId, mission_revision: 1, title, requirements: title + '.', consumer: 'fixture-claude', session: null })).result.object as string;
    };
    const running = await make('Running repair task');
    const reported = await make('Reported repair task');
    const waiting = await make('Waiting repair task');
    const takeRunning = await f.apply('fixture-codex', { operation: 'take', task: running, expected: f.thread(running).basis.task!.expected });
    void takeRunning;
    const takeReported = await f.apply('fixture-codex', { operation: 'take', task: reported, expected: f.thread(reported).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: reported, expected: f.thread(reported).basis.task!.expected, sortie: takeReported.result.key, summary: 'Ready for the judge.', evidence: [{ reference: 'browser fixture', observation: 'Delivered result.' }] });
    const takeWaiting = await f.apply('fixture-codex', { operation: 'take', task: waiting, expected: f.thread(waiting).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'wait', task: waiting, expected: f.thread(waiting).basis.task!.expected, sortie: takeWaiting.result.key, reason: 'Need a main answer.', resume_when: 'The other service needs a new reading.', uncertain: false, commit: null });
    await page.goto(`${f.origin}/agent-company/`);
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    const waits = page.locator('main').getByRole('region', { name: 'Waiting', exact: true });
    await expect(goals).toContainText('Running repair task');
    await expect(goals).toContainText('Reported repair task');
    await expect(goals).toContainText('Waiting repair task');
    // Running work must not be named as waiting on anybody.
    await expect(waits).not.toContainText('Running repair task');
    // Genuine waits are listed with the person who can move them.
    await expect(waits).toContainText('Reported repair task');
    await expect(waits).toContainText('Waiting repair task');
    // Reported uses the judge. A wait follows the routed conversation even when another session is mentioned.
    await expect(waits.locator('.row', { hasText: 'Reported repair task' })).toContainText('fixture-claude');
    await expect(waits.locator('.row', { hasText: 'Waiting repair task' })).toContainText('fixture-codex');
    await expect(waits.locator('.row', { hasText: 'Waiting repair task' })).not.toContainText('fixture-claude');
    await expect(waits.locator('.row[data-kind="work"]')).toHaveText([/Waiting \d+m/, /Waiting \d+m/]);
    await expect(goals.locator('time')).toHaveCount(2);
    // One task, one row: work rows count matches the two genuine waits.
    const workRows = await waits.locator('.row[data-kind="work"]').count();
    expect(workRows, 'one row per genuinely waiting task').toBe(2);
    const lines = f.look();
    expect(lines).toContain(`waiting ${await waits.locator('.row').count()} '.waiting'`);
    expect(lines).toContain(`reported ${reported} judge fixture-claude`);
    expect(lines).toContain(`waiting ${waiting} session`);
    expect(lines).not.toContain(`waiting ${running} `);
  } finally { await f.close(); }
});

test('a main handoff moves the waiting row to the bound session', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    await company(f, page);
    const goalId = f.show().goals[0].mission;
    const thread0 = f.show().threads[0].id;
    const waiting = (await f.apply('fixture-codex', { operation: 'work', thread: thread0, basis: f.thread(thread0).basis, mission: goalId, mission_revision: 1, title: 'Waiting for main handoff', requirements: 'Handoff.', consumer: 'fixture-claude', session: null })).result.object as string;
    const take = await f.apply('fixture-codex', { operation: 'take', task: waiting, expected: f.thread(waiting).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'wait', task: waiting, expected: f.thread(waiting).basis.task!.expected, sortie: take.result.key, reason: 'Need a main answer.', resume_when: 'The other service needs a new reading.', uncertain: false, commit: null });
    await page.goto(`${f.origin}/agent-company/`);
    const waits = page.locator('main').getByRole('region', { name: 'Waiting', exact: true });
    await expect(waits.locator('.row', { hasText: 'Waiting for main handoff' })).toContainText('fixture-codex');
    expect(f.look()).toContain(`waiting ${waiting} session fixture-codex`);
    // A side discussion cannot reroute the wait or let this session see
    // the task wait in an inbox containing only the side discussion.
    await f.apply('commander', { operation: 'discuss', target: { kind: 'task', id: waiting }, body: 'Discuss the same task elsewhere.', session: 'fixture-claude' });
    expect(f.look()).toContain(`waiting ${waiting} session fixture-codex`);
    expect(f.inbox('fixture-claude').waiting?.some(w => w.kind === 'work' && w.task === waiting)).toBe(false);
    // Bind the second enrolled session as main; the row follows the bound session.
    const commission = f.show().commissions.find(c => c.role === 'main' && !c.revoked_at)!;
    await f.apply('fixture-claude', { operation: 'bind', commission: commission.id, generation: commission.generation, session: 'fixture-claude', reason: 'Handoff to the second session.', evidence: [{ reference: 'browser fixture', observation: 'Bound the second session.' }] });
    await page.goto(`${f.origin}/agent-company/`);
    await expect(waits.locator('.row', { hasText: 'Waiting for main handoff' })).toContainText('fixture-claude');
    expect(f.look()).toContain(`waiting ${waiting} session fixture-claude`);
  } finally { await f.close(); }
});

test('a tall waiting list does not push Goals off the phone first screen', async ({ browser }) => {
  test.setTimeout(90000);
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  const f = new Fixture();
  try {
    await f.start();
    const work = await company(f, page);
    await f.apply('fixture-claude', { operation: 'comment', thread: f.show().comments[0].thread, body: 'Confirm the matching release.', request_reply: true });
    // Add five more messages to the original request.
    for (let i = 0; i < 5; i++) {
      await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Tall waiting message ${i + 1}.`, session: 'fixture-codex' });
    }
    await submitReport(f, work);
    await page.goto(`${f.origin}/agent-company/`);
    const decisions = page.locator('main').getByRole('region', { name: 'Decisions waiting for you', exact: true });
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    const waits = page.locator('main').getByRole('region', { name: 'Waiting', exact: true });
    const owed = page.locator('main').getByRole('region', { name: 'Messages waiting for a reply', exact: true });
    await expect(owed.locator('[data-owed]', { hasText: 'Confirm the matching release.' })).toContainText('fixture-claude → fixture-codex');
    await expect(owed.locator('[data-owed]').filter({ hasText: 'Tall waiting message' })).toHaveCount(5);
    await expect(goals).toContainText('First use works');
    // Goal rows themselves fit on the first screen at phone portrait, not just the header.
    const goalsBox = await goals.locator('[data-goal]').first().boundingBox();
    expect(goalsBox && goalsBox.y + goalsBox.height <= 844, 'goal row fits the 844px first screen').toBe(true);
    const [d, g, w, o] = await Promise.all([decisions, goals, waits, owed].map(section => section.evaluate(el => el.getBoundingClientRect().top)));
    expect(g, 'goals after decisions').toBeGreaterThan(d);
    expect(w, 'waiting after goals').toBeGreaterThan(g);
    expect(o, 'owed after goals').toBeGreaterThan(g);
    await goals.getByRole('button', { name: 'Waiting ↓' }).tap();
    await expect(waits.locator('.head')).toBeInViewport();
  } finally { await context.close(); await f.close(); }
});

test('toolbar labels are readable and Home returns to level 0 from any view', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const toolbar = page.getByRole('toolbar', { name: 'Views', exact: true });
    // This fixture has machine evidence but no Overlord quota connection.
    await expect(toolbar.locator('.tab-label')).toHaveText(['Machines', 'Home', 'Boards', 'Recent', 'Links', 'Settings']);
    await expect(page.getByLabel('Collapse the sidebar')).toBeVisible();
    await page.setViewportSize({ width: 1280, height: 360 });
    await page.locator('.stage').evaluate(el => { el.scrollTop = el.scrollHeight; });
    await expect(page.getByLabel('New request', { exact: true })).not.toBeInViewport();
    await toolbar.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(page.getByLabel('New request', { exact: true })).toBeInViewport();
    // Links then Home: the first screen comes back in one tap.
    await toolbar.getByRole('button', { name: 'Links', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Links', exact: true })).toBeVisible();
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
    const terminal = page.getByRole('button', { name: 'Terminals', exact: true });
    if (await terminal.isVisible()) {
      await terminal.click();
      const during = (await home.boundingBox())!;
      expect(Math.abs(during.y - before.y)).toBeLessThanOrEqual(1);
      expect(Math.abs(during.x - before.x)).toBeLessThanOrEqual(1);
      await page.getByRole('button', { name: 'Terminals', exact: true }).click();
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
    const home = page.getByRole('toolbar').getByLabel('Home', { exact: true });
    const at = await home.boundingBox();
    await page.getByRole('button', { name: 'Collapse the sidebar', exact: true }).click();
    expect(await home.boundingBox()).toEqual(at);
    const expand = page.getByRole('button', { name: 'Expand the sidebar' });
    await expect(expand).toHaveAttribute('aria-expanded', 'false');
    const edge = (await page.locator('.side').boundingBox())!.width;
    const handle = (await expand.boundingBox())!;
    expect(handle.x).toBeLessThan(edge);
    expect(handle.x + handle.width).toBeGreaterThan(edge);
    await page.setViewportSize({ width: 844, height: 390 });
    await page.evaluate(() => document.documentElement.style.setProperty('--sl', '47px'));
    const boards = page.getByRole('button', { name: 'Boards and decisions' });
    expect((await boards.boundingBox())!.x).toBeGreaterThanOrEqual(47);
    await expect(page.locator('.side')).toBeInViewport({ ratio: 1 });
    await expect(home).toBeInViewport({ ratio: 1 });
    const narrow = await home.boundingBox();
    await boards.click();
    await expect(page.getByLabel('Find a conversation')).toBeVisible();
    expect(await home.boundingBox()).toEqual(narrow);
    await page.setViewportSize({ width: 1280, height: 800 });
    await expect(page.getByLabel('Find a conversation')).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Expand the sidebar', exact: true })).toBeVisible();
    // Even collapsed, the stage renders the decisions section (possibly empty).
    await expect(page.getByRole('region', { name: 'Decisions waiting for you', exact: true })).toBeVisible();
    await expect(page.locator('nav.side [data-decision]')).toHaveCount(0);
  } finally { await f.close(); }
});

// Level 0 with five goals and three decisions, photographed at the three widths the commander uses.
// The waits are days long and one goal lives in another repository, so the facts row carries real lengths.
const DENSITY_SIZES = [{ name: '390x844-touch', width: 390, height: 844, touch: true }, { name: '844x390-touch', width: 844, height: 390, touch: true }, { name: '1280x800', width: 1280, height: 800, touch: false }, { name: '1920x1080', width: 1920, height: 1080, touch: false }] as const;
const LONG_REPOSITORY = 'installation-observations-review';
const DENSITY_GOALS = [
  ['First use works without my help', LONG_REPOSITORY, ['Observe the installation journey', 'Name the failing caller']],
  ['Proofs replace tests', 'ac', ['No comments except annotations', 'Fresh-eye as more meaningful input']],
  ['Page follows the legacy style', 'ac', ['페이지 스타일']],
  ['작업자가 main을 기다리는 일 줄이기 (레거시 hook·cron에서)', 'ac', ['빈 슬롯이 있으면 각 머신이 스스로 일을 집는다', 'Reading follows links in place, like Obsidian, and comes back', 'Noninteractive duty officer']],
  ['진행 중인 목표를 제품의 영역별로 찾는다', 'ac', ['영역에서 목표를 찾고 요청 상대와 설치별 성능을 확인한다']],
] as const;
// The goals region measured at 1280x800 on eb021f3b with the shorter repository name, before goals shared the width.
const GOALS_HEIGHT_BEFORE = 475;

async function seedDensity(f: Fixture, page: Page) {
  await f.apply('commander', { operation: 'repository', slug: LONG_REPOSITORY, remote: null, reason: 'A goal of another repository.' });
  await f.connect(page);
  const first = await f.say(page, 'Make first use work without my help.');
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  await f.enroll(); await f.frame(first);
  const source = f.show().comments[0].source;
  const tasks: string[] = [];
  for (const [title, repository, works] of DENSITY_GOALS) {
    const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: f.thread(first).basis, mission: null, mission_revision: null, repository, title, intent: 'Own it.', source, reason: 'Interpret the original request' })).result.object;
    for (const work of works) {
      const requirements = Array.from({ length: title.length % 5 + 2 }, (_, i) => `${i + 1}. ${work} condition ${i + 1}.`).join('\n');
      tasks.push((await f.apply('fixture-codex', { operation: 'work', thread: first, basis: f.thread(first).basis, mission: goal, mission_revision: 1, repository, title: work, requirements, consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string);
    }
  }
  const ask = async (thread: string, body: string) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body, options: ['Installation only', 'Whole first use'], respondent: 'commander', affects: [], supersedes: null })).key as string;
  await ask(tasks[0]!, 'Which scope is reserved for this observation of the installer that failed on the second machine?');
  // One decision the commander sent back to be redone, and one that replaces such a decision.
  const mending = await ask(tasks[2]!, 'Keep the old installer log until the repair lands?');
  await f.apply('commander', { operation: 'request_mend', thread: tasks[2], question: mending, reason: 'Say which log.' });
  const replaced = await ask(tasks[5]!, 'Read the pages in the order of the legacy board?');
  await f.apply('commander', { operation: 'request_mend', thread: tasks[5], question: replaced, reason: 'Name the order.' });
  await f.apply('fixture-codex', { operation: 'comment', thread: tasks[5], body: 'Redo this decision: name the order.' });
  await ask(tasks[5]!, 'Read the pages top to bottom, decisions first, as the legacy board did?');
}

test('level 0 keeps each decision fact row on one line on a phone and lays goals side by side on a wide screen', async ({ browser }, info) => {
  test.setTimeout(180000);
  const f = new Fixture();
  try {
    await f.start();
    const setup = await browser.newPage();
    await seedDensity(f, setup);
    await setup.close();
    for (const size of DENSITY_SIZES) {
      const context = await browser.newContext({ viewport: { width: size.width, height: size.height }, hasTouch: size.touch, isMobile: size.touch });
      const page = await context.newPage();
      // Two days and fourteen hours later, so the wait reads at its widest.
      await page.clock.install({ time: new Date(Date.now() + (62 * 60 + 5) * 60000) });
      await f.connect(page);
      const decisions = page.getByRole('region', { name: 'Decisions waiting for you', exact: true });
      await expect(decisions.locator('[data-decision]')).toHaveCount(3);
      await expect(decisions.locator('time').first()).toContainText('2d 14h');
      await expect(decisions.locator('.facts b')).toHaveCount(1);
      await expect(decisions.locator('.facts .replaces')).toHaveCount(1);
      const repository = decisions.getByRole('link', { name: LONG_REPOSITORY, exact: true });
      await expect(repository).toHaveAttribute('title', LONG_REPOSITORY);
      await expect(repository).toHaveAttribute('href', '/agent-company/' + LONG_REPOSITORY);
      const link = await repository.boundingBox();
      expect(link!.width).toBeGreaterThanOrEqual(44);
      if (size.touch) expect(link!.height).toBe(44);
      const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
      await expect(goals.locator('[data-goal]')).toHaveCount(DENSITY_GOALS.length);
      await page.evaluate(() => scrollTo(0, 0));
      await page.screenshot({ path: info.outputPath(`level0-${size.name}.png`) });
      await goals.evaluate(el => el.scrollIntoView());
      await page.screenshot({ path: info.outputPath(`level0-goals-${size.name}.png`) });
      // Lines of a fact row: children whose vertical ranges overlap share a line; the redo notes take their own.
      const facts = await decisions.locator('.facts').evaluateAll(rows => rows.map(row => {
        const boxes = [...row.children].filter(child => !child.matches('b, .replaces')).map(child => child.getBoundingClientRect()).sort((a, b) => a.top - b.top);
        const lines = boxes.reduce((count, box, i) => count + (i && box.top >= boxes[i - 1]!.bottom ? 1 : 0), 1);
        const goal = row.querySelector('.board a')!.getBoundingClientRect();
        return { lines, overflow: row.scrollWidth - row.clientWidth, goalWidth: Math.round(goal.width), goalHeight: Math.round(goal.height), row: Math.round(row.getBoundingClientRect().width) };
      }));
      const columns = await goals.locator('[data-goal]').evaluateAll(cards => new Set(cards.map(card => Math.round(card.getBoundingClientRect().left))).size);
      const height = await goals.evaluate(el => Math.round(el.getBoundingClientRect().height));
      const overflow = await page.evaluate(() => [document.documentElement.scrollWidth - innerWidth, ...[...document.querySelectorAll('.stage')].map(el => el.scrollWidth - el.clientWidth)]);
      console.log(JSON.stringify({ size: size.name, link, facts, columns, goalsHeight: height, overflow }));
      expect(overflow.every(x => x <= 0), 'no sideways scroll').toBe(true);
      for (const row of facts) {
        expect(row.lines, `${size.name} fact row on one line`).toBe(1);
        expect(row.overflow).toBeLessThanOrEqual(0);
        if (size.touch) expect(row.goalHeight, 'goal link keeps the touch height').toBeGreaterThanOrEqual(44);
        expect(row.goalWidth, 'goal name keeps a readable width').toBeGreaterThanOrEqual(100);
      }
      if (size.width >= 1280) {
        expect(columns, 'goals share the wide screen in two columns').toBe(2);
        const gap = await goals.evaluate(el => Math.round(el.getBoundingClientRect().right - Math.max(...[...el.querySelectorAll('[data-goal]')].map(card => card.getBoundingClientRect().right))));
        expect(gap, 'the goal columns reach the right edge').toBeLessThanOrEqual(1);
        if (size.width === 1280) expect(height).toBeLessThan(GOALS_HEIGHT_BEFORE);
      } else expect(columns, 'one column of goals on a phone').toBe(1);
      await context.close();
    }
  } finally { await f.close(); }
});
