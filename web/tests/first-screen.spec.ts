import { join, resolve } from 'node:path';
import { mkdirSync, writeFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { test, expect, type Browser, type Page } from '@playwright/test';
import { expectState, Fixture, recordState, wake } from './workspace-fixture.ts';

async function company(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll();
  const source = (await f.state()).comments[0].source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object;
  const work = async (title: string, requirements: string) => f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goal, mission_revision: 1, title, requirements, consumer: 'fixture-claude', session: null });
  await work('Observe the journey', '1. The failed caller is kept.\n2. The cause is named.');
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  return work;
}

async function submitReport(f: Fixture, work: Awaited<ReturnType<typeof company>>) {
  const reported = (await work('Waiting for review', 'Order.')).result.object as string;
  const take = await f.apply('fixture-codex', { operation: 'take', task: reported, expected: (await f.thread(reported)).basis.task!.expected });
  await f.apply('fixture-codex', { operation: 'report', task: reported, expected: (await f.thread(reported)).basis.task!.expected, sortie: take.result.key, summary: 'Ready.', evidence: [{ reference: 'browser fixture', observation: 'Delivered.' }] });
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
    const peers = root.querySelectorAll('.composer, .board-section, .section-title, [data-decision], [data-goal], .waiting .row, [data-owed], .also, .changed');
    for (const el of peers) {
      const rect = el.getBoundingClientRect();
      if (Math.abs(rect.left - left) > 1 || Math.abs(rect.right - right) > 1) errors.push(`${el.className} edges ${rect.left}–${rect.right}, expected ${left}–${right}`);
      const paint = getComputedStyle(el);
      if (el.matches('[data-decision], [data-goal], [data-owed]')) {
        if (paint.backgroundColor !== card) errors.push(`${el.className} card background`);
      } else if (!el.matches('.changed') && ![canvas, 'rgba(0, 0, 0, 0)'].includes(paint.backgroundColor)) {
        errors.push(`${el.className} canvas background`);
      }
      if (paint.backgroundImage !== 'none') errors.push(`${el.className} background image`);
    }
    // The request uses the shared frame: its controls follow the input in the same column as the conversation and decision composers.
    const text = root.querySelector('.composer:not(.board-keyboard) .text'), row = root.querySelector('.composer:not(.board-keyboard) .row');
    const gap = text && row ? row.getBoundingClientRect().top - text.getBoundingClientRect().bottom : 0;
    if (gap < -1 || gap > 16) errors.push('request controls do not follow the input');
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
  const seq = [pick('form[aria-label="New request composer"]'), pick('[aria-label="Decisions waiting for you"]'), pick('[aria-label="Goals"]'), pick('[aria-label="Waiting"]'), pick('[aria-label="Products"]'), pick('[aria-label="Open promises"]'), pick('[aria-label="Whiteboards"]')];
  const ordered = seq.filter(Boolean) as HTMLElement[];
  return ordered.length >= 5 && ordered.every((el, i, all) => i === 0 || (all[i - 1].compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING));
});

test('goals show squares and counts with no tap and list work on one tap; decisions live in Decisions, not Waiting', async ({ page }) => {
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
    // The ready task is on the goal's pulse with no tap: nobody has taken it yet.
    await expect(goals.locator('[data-turn]', { hasText: 'Observe the journey' })).toContainText('Nobody yet · not taken yet');
    // A thread hold keeps the ready task out of the pool, so the pulse names the hold and asks nobody to take it.
    const ready = (await f.state()).goals.flatMap(g => g.pulse?.turns ?? []).find(t => t.title === 'Observe the journey')!.task;
    await f.apply('fixture-codex', { operation: 'hold', thread: ready, seconds: 60, reason: 'Wait for the gate' });
    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 800 });
      await page.goto(`${f.origin}/agent-company/`);
      const row = goals.locator(`[data-turn="${ready}"]`);
      await expect(row).toContainText(/^On hold · no worker named · Observe the journey · unclaimed for/);
      // No premortem sample names this goal, so it reads as not checked, never as healthy.
      await expect(goals.locator('[data-check]')).toHaveText(/^Not checked yet · no sample$/);
      await expect(goals.locator('[data-check]')).toHaveAttribute('data-check', 'unobserved');
    }
    await f.apply('fixture-codex', { operation: 'hold', thread: ready, seconds: 0, reason: 'The gate passed' });
    await page.goto(`${f.origin}/agent-company/`);
    await expect(goals.locator(`[data-turn="${ready}"]`)).toContainText('Nobody yet · not taken yet');
    // A question makes a decision card; Waiting must not repeat it.
    const thread = (await f.state()).threads[0].id;
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which action first?\n\n- Review the installation log\n- Check the path\n- Keep evidence\n- Contact the owner', options: ['Observe', 'Repair'], respondent: 'commander', affects: [], supersedes: null, grounds: 'Grounds for the choice.' });
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('[data-decision]')).not.toHaveCount(0);
    await expect(page.locator('main').getByRole('region', { name: 'Decisions waiting for you', exact: true })).toContainText('Which action first?');
    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 800 });
      await checkStack(page);
      await page.locator('[data-decision] .grounds').first().click();
      const detail = page.locator('[data-decision-target]').first();
      await expect(detail.locator('.body-html').first()).toContainText('Contact the owner');
      await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByLabel('Your answer', { exact: true })).toHaveCSS('background-color', await page.locator('body').evaluate(el => getComputedStyle(el).backgroundColor));
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    }
    // Ready work is on the goal's pulse, not a wait.
    await expect(goals.locator('[data-turn]')).toHaveCount(1);
  } finally { await f.close(); }
});

test('waiting lists only genuine waits with the person who can move them; running work stays in Goals', async ({ page }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    await company(f, page);
    const goalId = (await f.state()).goals[0].mission;
    // Create three kinds of work beside the ready one: running, reported, waiting.
    const make = async (title: string) => {
      const thread = (await f.state()).threads[0].id;
      return (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goalId, mission_revision: 1, title, requirements: title + '.', consumer: 'fixture-claude', session: null })).result.object as string;
    };
    const running = await make('Running repair task');
    const reported = await make('Reported repair task');
    await f.apply('commander', { operation: 'grant', session: 'fixture-claude', scope: { kind: 'target', key: `task:${reported}` }, capabilities: ['assess'], source: (await f.state()).comments[0].source, reason: 'Designated reviewer may assess this task.' });
    const waiting = await make('Waiting repair task');
    const takeRunning = await f.apply('fixture-codex', { operation: 'take', task: running, expected: (await f.thread(running)).basis.task!.expected });
    void takeRunning;
    const takeReported = await f.apply('fixture-codex', { operation: 'take', task: reported, expected: (await f.thread(reported)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: reported, expected: (await f.thread(reported)).basis.task!.expected, sortie: takeReported.result.key, summary: 'Ready for the judge.', evidence: [{ reference: 'browser fixture', observation: 'Delivered result.' }] });
    const takeWaiting = await f.apply('fixture-codex', { operation: 'take', task: waiting, expected: (await f.thread(waiting)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'wait', task: waiting, expected: (await f.thread(waiting)).basis.task!.expected, sortie: takeWaiting.result.key, reason: 'Need a main answer.', resume_when: 'The other service needs a new reading.', uncertain: false, commit: null });
    await page.goto(`${f.origin}/agent-company/`);
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    const waits = page.locator('main').getByRole('region', { name: 'Waiting', exact: true });
    // Every unfinished task is on its goal's pulse with whose turn it is, what comes next and since which record.
    const turn = (task: string) => goals.locator(`[data-turn="${task}"]`);
    await expect(turn(running)).toContainText(/working · Running repair task · taken \d+m ago/);
    // Reported uses the judge. A wait follows the routed conversation even when another session is mentioned.
    await expect(turn(reported)).toHaveAttribute('data-who', 'fixture-claude');
    await expect(turn(reported)).toContainText(/to assess the report · Reported repair task · reported \d+m ago/);
    await expect(turn(waiting)).toHaveAttribute('data-who', 'fixture-codex');
    await expect(turn(waiting)).toContainText(/main · waiting on a condition · Waiting repair task · waiting \d+m/);
    await expect(turn(waiting)).not.toContainText('The other service needs a new reading');
    // The two genuine waits are drawn once, on the goal, so Waiting does not draw them again.
    await expect(waits.locator('[data-kind="work"]')).toHaveCount(0);
    for (const task of [running, reported, waiting]) await expect(page.locator(`main [data-turn="${task}"]`)).toHaveCount(1);
    const lines = f.look();
    expect(lines).toContain(`waiting 2 '.waiting'`);
    expect(lines).toContain(`reported ${reported} judge fixture-claude`);
    expect(lines).toContain(`waiting ${waiting} session`);
    expect(lines).not.toContain(`waiting ${running} `);
    // A side discussion cannot reroute the wait or let this session see
    // the task wait in an inbox containing only the side discussion.
    await f.apply('commander', { operation: 'discuss', target: { kind: 'task', id: waiting }, body: 'Discuss the same task elsewhere.', session: 'fixture-claude' });
    expect(f.look()).toContain(`waiting ${waiting} session fixture-codex`);
    expect(f.inbox('fixture-claude').waiting?.some(w => w.kind === 'work' && w.task === waiting)).toBe(false);
    // Bind the second enrolled session as main; the row follows the bound session.
    const commission = (await f.state()).commissions.find(c => c.role === 'main' && !c.revoked_at)!;
    await f.apply('fixture-claude', { operation: 'bind', commission: commission.id, generation: commission.generation, session: 'fixture-claude', reason: 'Handoff to the second session.', evidence: [{ reference: 'browser fixture', observation: 'Bound the second session.' }] });
    await page.goto(`${f.origin}/agent-company/`);
    await expect(turn(waiting)).toHaveAttribute('data-who', 'fixture-claude');
    expect(f.look()).toContain(`waiting ${waiting} session fixture-claude`);
  } finally { await f.close(); }
});

test('each goal reads accepted of all, its latest result and its oldest turns by area on the phone first read and the full board', async ({ browser }) => {
  test.setTimeout(180000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const desk = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  try {
    await f.start();
    const page = await phone.newPage();
    await company(f, page);
    const { goals: goalRows, threads } = await f.state();
    const large = goalRows[0].mission;
    const thread = threads[0].id;
    const conditions = Array.from({ length: 12 }, (_, i) => `${i + 1}. Condition ${i + 1} holds.`).join('\n');
    const long = 'A long condition that names the exact screen, the width, the tap that opens it and the evidence that settles it, so that it cannot fit on one line of a phone.';
    const make = async (title: string, requirements = conditions) => (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: large, mission_revision: 1, title, requirements, consumer: 'commander', session: null })).result.object as string;
    const take = async (task: string) => (await f.apply('fixture-codex', { operation: 'take', task, expected: (await f.thread(task)).basis.task!.expected })).result.key as string;
    const report = async (task: string) => { const sortie = await take(task); return (await f.apply('fixture-codex', { operation: 'report', task, expected: (await f.thread(task)).basis.task!.expected, sortie, summary: 'Ready.', evidence: [{ reference: 'browser fixture', observation: 'Delivered.' }] })).result.key as string; };
    const accepted: string[] = [];
    for (const n of [1, 2, 3, 4]) {
      const task = await make(`Accepted part ${n}`);
      accepted.push(task);
      const reported = await report(task);
      await f.apply('commander', { operation: 'assess', task, expected: (await f.thread(task)).basis.task!.expected, report: reported, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'browser fixture', observation: 'Counterexample: nothing delivered.\nRuled out by reading the result.' }] });
    }
    for (const n of [1, 2, 3]) await report(await make(`Reported part ${n}`));
    const dropped = await make('Dropped part');
    await f.apply('commander', { operation: 'cancel', task: dropped, expected: (await f.thread(dropped)).basis.task!.expected, reason: 'No longer needed.' });
    const late = [await make('Ready part 1'), await make('Ready part 2'), await make('Ready part 3', `${conditions}\n13. ${long}`)];
    // A small goal in a later area has one report for the viewer.
    const own = (await f.apply('commander', { operation: 'open', title: 'Readable board on a phone', body: 'Readable board on a phone', requirements: 'Inspect the board.', consumer: 'commander', session: null })).result.object as string;
    const small = (await f.state()).goals.find(g => g.work.some(w => w.task === own))!.mission;
    await f.apply('commander', { operation: 'place_goal', mission: large, area: 'board', previous: null, reason: 'This goal concerns the board.' });
    await f.apply('commander', { operation: 'place_goal', mission: small, area: 'company', previous: null, reason: 'This goal concerns the company.' });
    const ownReport = await report(own);

    // The phone's first read stays light: no full board request, yet each goal's pulse is there.
    // Leave the previous full-board document and its polling before arming this measurement.
    await page.goto('about:blank');
    const views = recordState(page);
    await page.goto(`${f.origin}/agent-company/`);
    const rest = page.getByRole('button', { name: 'Open goals and conversations', exact: true });
    await expect(rest).toBeVisible();
    const early = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    await expect(early.locator(`[data-goal="${large}"] [data-last]`)).toContainText(/^4 of 11 accepted · last accepted \d+m ago by You — Accepted part \d ↗$/);
    await expect(early.locator(`[data-goal="${small}"] [data-turn="${own}"]`)).toContainText('You · to assess the report');
    await expectState(views, 'first');
    const beforeTap = views.length;
    await rest.click();
    await expect(page.locator('main').getByRole('region', { name: 'Goals', exact: true })).toBeVisible();
    await expectState(views, 'first', 'board');
    const firstBoard = views.findIndex(v => v.view === 'board');
    expect(firstBoard, `views through the tap: ${JSON.stringify(views)}`).toBeGreaterThanOrEqual(beforeTap);

    const pages = [page, await desk.newPage()];
    await pages[1]!.goto(`${f.origin}/agent-company/`);
    await pages[1]!.getByLabel('Access key', { exact: true }).fill(f.token);
    await pages[1]!.getByRole('button', { name: 'Connect', exact: true }).click();
    for (const p of pages) {
      const goals = p.locator('main').getByRole('region', { name: 'Goals', exact: true });
      await expect(goals.locator(`[data-goal="${small}"]`)).toBeVisible();
      await expect(goals.locator('h3.area')).toHaveText(['화이트보드', '중대']);
      await expect(goals.locator('h3.area a').first()).toHaveAttribute('href', /area%3Aac%3Aboard|area:ac:board/);
      const big = goals.locator(`[data-goal="${large}"]`);
      // Accepted of all uncancelled work is a state, not a rate; the oldest four turns follow and the rest are counted.
      await expect(big.locator('[data-last]')).toContainText(/^4 of 11 accepted · last accepted/);
      await expect(big.locator('[data-turn]')).toHaveCount(4);
      // The oldest turn comes first: the first task, still waiting for pickup, then the reports for the judge.
      await expect(big.locator('[data-turn]').first()).toContainText(/^Nobody yet · not taken yet · Observe the journey · ready for pickup \d+m/);
      await expect(big.locator('[data-turn]').nth(1)).toContainText(/^You · to assess the report · Reported part 1 · reported \d+m ago/);
      await expect(big.locator('.more')).toHaveText('+3 more on the goal board ↗');
      const clip = await big.locator('.squares-row .squares').evaluate(el => {
        const bottom = el.getBoundingClientRect().bottom;
        const visible = Array.from(el.children).filter(square => square.getBoundingClientRect().top < bottom);
        return { rows: new Set(visible.map(square => square.getBoundingClientRect().top)).size, folded: el.scrollHeight > el.clientHeight };
      });
      expect(clip.rows).toBeGreaterThan(0);
      expect(clip.rows).toBeLessThanOrEqual(2);
      // 135 squares fill more than two rows only on the phone.
      if (p.viewportSize()!.width < 900) expect(clip.folded).toBe(true);
      // Each turn is drawn once: Waiting leaves out what the goal cards draw.
      for (const task of [own, ...late]) expect(await p.locator(`main [data-turn="${task}"]`).count()).toBeLessThanOrEqual(1);
      await big.locator('button[data-conditions]').click();
      await expect(big.locator('.conditions li')).toHaveCount(2 + 11 * 12 + 1);
      // An opened condition reads in full: the long one wraps instead of being cut.
      const read = await big.locator('.conditions li', { hasText: 'A long condition' }).locator('span').last().evaluate(el => [el.scrollWidth <= el.clientWidth, el.getBoundingClientRect().height / parseFloat(getComputedStyle(el).lineHeight)]);
      expect(read[0]).toBe(true);
      if (p.viewportSize()!.width < 900) expect(read[1]).toBeGreaterThan(1.5);
      // Expanded conditions must show the last square, not match integer CSS metrics.
      await expect.poll(() => big.locator('.squares-row .squares').evaluate(el => {
        const last = el.lastElementChild!.getBoundingClientRect();
        return (last.top + last.bottom) / 2 <= el.getBoundingClientRect().bottom;
      })).toBe(true);
      await expect(big.getByRole('link', { name: 'First use works' })).toHaveAttribute('href', /mission/);
    }
    // A question on the first pickup also affects a report on a different thread.
    // Both leave the list before the cutoff. The other judges still have work.
    const initial = (await f.state()).goals.find(g => g.mission === large)!.pulse!.turns.map(t => t.task);
    const [pickup, affected, independent] = initial;
    const question = await f.apply('fixture-codex', { operation: 'question', thread: pickup, basis: (await f.thread(pickup)).basis, body: 'Which part should go first?', options: [], respondent: 'commander', affects: [{ kind: 'task', id: affected }], supersedes: null });
    for (const pending of [true, false]) {
      if (!pending) await f.apply('commander', { operation: 'answer', thread: pickup, question: question.key, basis: question.result.response_basis, body: 'Continue in order.' });
      const waits = (await f.state()).waiting!.map(w => w.kind === 'work' ? w.task : w.thread);
      expect(waits).toContain(independent);
      expect(waits.includes(affected)).toBe(!pending);
      const expected = pending ? [...initial.slice(2), ...late.slice(0, 2)] : initial;
      for (const p of pages) {
        await p.goto(`${f.origin}/agent-company/`);
        const card = p.locator(`main [data-pulse="${large}"]`);
        await expect(card.locator('.more')).toHaveText(`+${pending ? 1 : 3} more on the goal board ↗`);
        expect(await card.locator('[data-turn]').evaluateAll(rows => rows.map(row => row.getAttribute('data-turn')))).toEqual(expected);
        await expect(p.locator('[data-decision]', { hasText: 'Which part should go first?' })).toHaveCount(pending ? 1 : 0);
      }
    }
    // The only report is held by someone else's question, including on the first phone read.
    const other = await f.apply('fixture-codex', { operation: 'question', thread: own, basis: (await f.thread(own)).basis, body: 'Check this result?', options: [], respondent: 'fixture-codex', affects: [{ kind: 'task', id: own }], supersedes: null });
    for (const p of pages) {
      await p.goto(`${f.origin}/agent-company/`);
      const link = p.locator(`main [data-pulse="${small}"] [data-respondent="fixture-codex"] a`);
      await expect(link).toHaveText('Waiting for main to answer ↗');
      await expect(link).toHaveAttribute('href', new RegExp(`/${own}$`));
    }
    await f.apply('fixture-codex', { operation: 'answer', thread: own, question: other.key, basis: other.result.response_basis, body: 'Checked.' });
    for (const p of pages) {
      await p.goto(`${f.origin}/agent-company/`);
      await expect(p.locator(`main [data-pulse="${small}"] [data-turn="${own}"]`)).toContainText('You · to assess the report');
    }
    // A question on a late task and one on accepted work turn squares red; the question is drawn by its
    // decision card, never as a second row on the goal.
    const ask = async (on: string, where = on) => (await f.apply('fixture-codex', { operation: 'question', thread: where, basis: (await f.thread(where)).basis, body: 'Which boundary?', options: [], respondent: 'commander', affects: [{ kind: 'task', id: on }], supersedes: null }));
    await ask(late[2]!);
    const onAccepted = await ask(accepted[0]!, thread);
    await page.goto(`${f.origin}/agent-company/`);
    await f.whole(page);
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    const big = goals.locator(`[data-goal="${large}"]`);
    await big.scrollIntoViewIfNeeded();
    await expect(big.locator('.squares-row [data-square]').first()).toHaveAttribute('data-square', 'undecided');
    await expect(big.locator('.squares-row [data-square="undecided"]').last()).toBeInViewport();
    await expect(big.locator(`[data-turn="${accepted[0]}"]`)).toHaveCount(0);
    // Accepting the small goal's last task closes it; a question asked before that keeps its card,
    // while the count of open goals drops and the closed goal names no turn.
    const last = await ask(own);
    await f.apply('commander', { operation: 'assess', task: own, expected: (await f.thread(own)).basis.task!.expected, report: ownReport, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'browser fixture', observation: 'Counterexample: nothing delivered.\nRuled out by reading the result.' }] });
    expect((await f.state()).goals.find(g => g.mission === small)!.closed).toBe(false);
    expect((await f.state()).goals.find(g => g.mission === small)!.awaiting_outcome).toBe(true);
    for (const p of pages) {
      await p.goto(`${f.origin}/agent-company/`);
      await f.whole(p);
      const pending = p.locator('main').getByRole('region', { name: 'Goals', exact: true }).locator(`[data-goal="${small}"]`);
      await expect(pending.locator('[data-awaiting-outcome]')).toHaveText('Awaiting goal outcome');
      await expect(pending.locator('[data-closed]')).toHaveCount(0);
    }
    const smallGoal = (await f.state()).goals.find(g => g.mission === small)!;
    await f.apply('commander', { operation: 'conclude_goal', mission: small, mission_revision: 1, work_key: smallGoal.work_key!, outcome: 'achieved', reason: 'The board is readable again.', evidence: [{ reference: 'browser fixture', observation: 'Checked the accepted result.' }] });
    expect((await f.state()).goals.find(g => g.mission === small)!.closed).toBe(true);
    expect((await f.state()).goals.find(g => g.mission === small)!.awaiting_outcome).toBeUndefined();
    for (const p of pages) {
      await p.goto(`${f.origin}/agent-company/`);
      await f.whole(p);
      const closedGoal = p.locator('main').getByRole('region', { name: 'Goals', exact: true }).locator(`[data-goal="${small}"]`);
      await expect(closedGoal.locator('[data-closed]')).toHaveText('Achieved');
    }
    await page.goto(`${f.origin}/agent-company/`);
    await f.whole(page);
    await expect(goals.locator('.head .count')).toHaveText('1 open · 1 closed with open questions');
    const done = goals.locator(`[data-goal="${small}"]`);
    await expect(done.locator('[data-closed]')).toHaveText('Achieved');
    await expect(big.locator('[data-closed]')).toHaveCount(0);
    await expect(done.locator('[data-last]')).toContainText(/^1 of 1 accepted · last accepted \d+m ago by You — Readable board on a phone ↗$/);
    await expect(done.locator('[data-turn]')).toHaveCount(0);
    // At 320px nothing is cut sideways.
    await page.setViewportSize({ width: 320, height: 700 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
    expect(await goals.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
    // Once the questions are answered the closed goal leaves the overview.
    await f.apply('commander', { operation: 'answer', thread: own, question: last.key, basis: last.result.response_basis, body: 'The board as it is.' });
    await f.apply('commander', { operation: 'answer', thread, question: onAccepted.key, basis: onAccepted.result.response_basis, body: 'The board as it is.' });
    await page.reload();
    await f.whole(page);
    await expect(big.locator('[data-last]')).toContainText(/^4 of 11 accepted/);
    await expect(done).toHaveCount(0);
    await expect(goals.locator('.head .count')).toHaveText('1');

    await page.setViewportSize({ width: 390, height: 844 });
    // Lose the latest assessment in the fixture itself so both server projections
    // choose from mixed history. The earlier result keeps its date and link.
    // The server owns the store's writer lock while running, so stop it and edit
    // offline; never add a wait for a concurrent server write to finish.
    await f.stop();
    const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    try {
      db.prepare("UPDATE tasks SET document = json_remove(document, '$.assessments[0]') WHERE id = ?").run(accepted[3]);
    } finally { db.close(); }
    await f.restart();
    const mixed = (await f.state()).goals.find(g => g.mission === large)!;
    const previous = mixed.work.find(w => w.task === accepted[2])!.accepted!;
    expect(mixed.pulse).toMatchObject({ latest_known: false, last: { task: accepted[2], at: previous.at } });
    for (const p of pages) {
      await p.goto(`${f.origin}/agent-company/`);
      const result = p.locator(`main [data-pulse="${large}"] [data-last] a`);
      await expect(result).toHaveText(/^accepted .* by You — Accepted part 3 ↗$/);
      await expect(result).toHaveAttribute('href', new RegExp(`/${accepted[2]}$`));
      await expect(result.locator('time')).toHaveAttribute('datetime', previous.at);
    }
  } finally { await phone.close(); await desk.close(); await f.close(); }
});

test('a tall waiting list does not push Goals off the first screen of the full board on a phone', async ({ browser }) => {
  test.setTimeout(90000);
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  const f = new Fixture();
  try {
    await f.start();
    const work = await company(f, page);
    await f.apply('fixture-claude', { operation: 'comment', thread: (await f.state()).comments[0].thread, body: 'Confirm the matching release.', request_reply: true });
    // Add five more messages to the original request.
    for (let i = 0; i < 5; i++) {
      await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Tall waiting message ${i + 1}.`, session: 'fixture-codex' });
    }
    await submitReport(f, work);
    await page.goto(`${f.origin}/agent-company/`);
    await f.whole(page);
    const decisions = page.locator('main').getByRole('region', { name: 'Decisions waiting for you', exact: true });
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    const owed = page.locator('main').getByRole('region', { name: 'Messages waiting for a reply', exact: true });
    await expect(owed.locator('[data-owed]', { hasText: 'Confirm the matching release.' })).toContainText('Claude worker → main');
    await expect(owed.locator('[data-owed]').filter({ hasText: 'Tall waiting message' })).toHaveCount(5);
    await expect(goals).toContainText('First use works');
    expect(await order(page), 'sections follow the work order').toBe(true);
    // Goal rows themselves fit on the first screen at phone portrait, not just the header.
    await expect(goals.locator('[data-goal]').first()).toBeInViewport({ ratio: 1 });
    const [d, g, o] = await Promise.all([decisions, goals, owed].map(section => section.evaluate(el => el.getBoundingClientRect().top)));
    expect(g, 'goals after decisions').toBeGreaterThan(d);
    expect(o, 'owed after goals').toBeGreaterThan(g);
    await goals.getByRole('button', { name: 'Waiting ↓' }).tap();
    await expect(owed.locator('.head')).toBeInViewport();
  } finally { await context.close(); await f.close(); }
});

test('Home stays in place across terminal-mode switches and a conversation offers no duplicate Home button', async ({ browser }) => {
  test.setTimeout(60000);
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const page = await context.newPage();
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const overflow = await page.getByRole('toolbar', { name: 'Views', exact: true }).locator('button').evaluateAll(els =>
      els.map(el => {
        const b = el.getBoundingClientRect(); const label = el.querySelector('.tab-label');
        return label ? { name: (label.textContent ?? '').trim(), fits: label.scrollWidth <= b.width + 1 && label.getBoundingClientRect().right <= b.right + 1 } : null;
      }).filter(Boolean));
    for (const entry of overflow as { name: string; fits: boolean }[]) expect(entry.fits, `label ${entry.name} fits the rail`).toBe(true);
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
    // The conversation header keeps Close but has no Home button beside the sidebar Home.
    await f.say(page, 'Open a conversation for Home.');
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await expect(pane).toBeVisible();
    await expect(pane.getByRole('button', { name: 'Home', exact: true })).toHaveCount(0);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).tap();
    await expect(pane).toBeHidden();
    await expect(page.getByRole('button', { name: 'Close conversation', exact: true })).toHaveCount(0); await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
  } finally { await context.close(); await f.close(); }
});

test('desktop Home restores the first screen and collapsing the sidebar keeps decisions visible', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const toolbar = page.getByRole('toolbar', { name: 'Views', exact: true });
    await expect(page.getByLabel('Collapse the sidebar')).toBeVisible();
    await page.setViewportSize({ width: 1280, height: 360 });
    await page.locator('.stage').evaluate(el => { el.scrollTop = el.scrollHeight; });
    await expect.poll(() => page.locator('.stage').evaluate(el => el.scrollTop), 'the board scrolls behind its request').toBeGreaterThan(0);
    await expect(page.getByLabel('New request', { exact: true }), 'the request stays pinned at the bottom while the board scrolls').toBeInViewport({ ratio: 1 });
    await toolbar.getByRole('button', { name: 'Home', exact: true }).click();
    await expect.poll(() => page.locator('.stage').evaluate(el => el.scrollTop)).toBe(0);
    await expect(page.getByLabel('New request', { exact: true })).toBeInViewport();
    // Links then Home: the first screen comes back in one tap.
    await toolbar.getByRole('button', { name: 'Links', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Links', exact: true })).toBeVisible();
    await toolbar.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(page.getByRole('form', { name: 'New request composer', exact: true })).toBeVisible();
    await page.setViewportSize({ width: 1280, height: 800 });
    const thread = await f.say(page, 'Decide what to do first.');
    await f.enroll();
    const body = 'Which change should we ship first?';
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options: ['Search', 'Settings'], respondent: 'commander', affects: [], supersedes: null, grounds: 'Both are ready.' });
    await page.goto(`${f.origin}/agent-company/`);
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
    await expect(page.getByRole('button', { name: 'Expand the sidebar', exact: true })).toBeVisible();
    const decisions = page.getByRole('main').getByRole('region', { name: 'Decisions waiting for you', exact: true });
    await expect(decisions.getByText(body, { exact: true })).toBeVisible();
  } finally { await f.close(); }
});

// Whether each goal is moving must read from the home. Each goal on the
// home reads accepted of all, its latest result with its age, and whose turn each unfinished task is,
// what comes next and since when — on a phone's first read and on the full board, each fact once.
test('a goal pulse reads the same at 390 first read and 1280, names a former main and survives a long title', async ({ browser }) => {
  test.setTimeout(150000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const desk = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  try {
    await f.start();
    const page = await phone.newPage();
    await f.connect(page);
    const thread = await f.say(page, 'Show me whether each goal moves.');
    await f.enroll();
    const source = (await f.state()).comments[0].source;
    const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'Goals read their progress', intent: 'Progress is visible.', source, reason: 'Interpret the request.' })).result.object as string;
    const quiet = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'A goal with no result yet', intent: 'Nothing accepted.', source, reason: 'Interpret the request.' })).result.object as string;
    const work = async (mission: string, title: string) => (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title, requirements: '1. It holds.', consumer: 'fixture-codex', session: null })).result.object as string;
    const long = 'A task title that names the screen, the width, the tap and the evidence in so many words that it must wrap on a phone without pushing anything sideways '.repeat(2).trim();
    const judged = await work(goal, long);
    const take = await f.apply('fixture-codex', { operation: 'take', task: judged, expected: (await f.thread(judged)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: judged, expected: (await f.thread(judged)).basis.task!.expected, sortie: take.result.key, summary: 'Ready for the judge.', evidence: [{ reference: 'browser fixture', observation: 'Delivered.' }] });
    const fresh = await work(quiet, 'Nobody has taken this');
    // The judge's main commission is revoked: the report now waits on a former main.
    await f.apply('commander', { operation: 'revoke_commission', commission: (await f.state()).commissions[0].id, reason: 'Rotate main.' });

    // Phone, first read: no full board is asked for, and each goal's pulse is already there.
    await page.goto('about:blank');
    const views = recordState(page);
    await page.goto(`${f.origin}/agent-company/`);
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    await expect(goals.locator(`[data-goal="${goal}"] [data-status]`)).toHaveText('1 awaiting assessment');
    await expect(goals.locator(`[data-goal="${goal}"] [data-last]`)).toHaveText('0 of 1 accepted · No accepted result yet');
    await expect(goals.locator(`[data-goal="${quiet}"] [data-status]`)).toHaveText('1 ready for pickup');
    await expect(goals.locator(`[data-goal="${goal}"] [data-work-details]`)).not.toHaveAttribute('open');
    await goals.locator(`[data-goal="${goal}"] [data-work-details] summary`).click();
    const row = goals.locator(`[data-turn="${judged}"]`);
    await expect(row).toBeInViewport();
    await expect(row).toHaveAttribute('data-former', 'true');
    await expect(row).toContainText(`former main · on hold awaiting judgment · ${long} · reported`);
    await expect(goals.locator(`[data-goal="${quiet}"] [data-turn="${fresh}"]`)).toContainText('Nobody yet · not taken yet · Nobody has taken this · ready for pickup');
    await expectState(views, 'first');
    // The long title wraps inside the phone width.
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    const phoneText = (await row.innerText()).replace(/\d+m/g, 'N');

    // Desktop, full board: the same row, drawn once on the screen, and not again under Waiting.
    const wide = await desk.newPage();
    await f.connect(wide);
    await wide.locator(`main [data-goal="${goal}"] [data-work-details] summary`).click();
    const deskRow = wide.locator(`main [data-turn="${judged}"]`);
    await expect(deskRow).toHaveCount(1);
    expect((await deskRow.innerText()).replace(/\d+m/g, 'N')).toBe(phoneText);
    await expect(wide.locator('main a:not([data-work-summary] a)').filter({ hasText: long })).toHaveCount(1);
    // Opening the row reaches the original conversation of the work.
    await deskRow.getByRole('link').click();
    await expect(wide.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('Ready for the judge.');
  } finally { await phone.close(); await desk.close(); await f.close(); }
});

async function enter(page: Page, f: Fixture) {
  await page.goto(`${f.origin}/agent-company/`);
  await page.getByLabel('Access key', { exact: true }).fill(f.token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
}

async function homeFixture(f: Fixture, page: Page) {
  await f.start();
  const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Make first use work without my help.', session: 'fixture-codex' })).result.thread as string;
  const notes = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Refresh the meeting notes after the next merge.', session: null })).result.thread as string;
  await f.enroll();
  const { comments } = await f.state();
  const source = comments.find(c => c.thread === thread && c.actor === 'commander')!.source;
  const notesSource = comments.find(c => c.thread === notes && c.actor === 'commander')!.source;
  const goal = async (title: string) => {
    const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title, intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object as string;
    for (let i = 0; i < 3; i++) await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title: `${title} work ${i + 1}`, requirements: `1. ${title} holds.`, consumer: 'commander', session: 'fixture-codex' });
    return mission;
  };
  const missions = [await goal('First use works'), await goal('Phone reads at a glance'), await goal('Recent shows replies'), await goal('Composer stays at the bottom'), await goal('Alerts have a lifetime')];
  const areas = ['board', 'board', 'conversation', 'company', 'company'];
  for (let i = 0; i < missions.length; i++) await f.apply('commander', { operation: 'place_goal', mission: missions[i]!, area: areas[i]!, previous: null, reason: 'Place.' });
  const tasks = (await f.state()).goals.flatMap(g => g.work.map(w => w.task));
  const take = async (task: string) => (await f.apply('fixture-codex', { operation: 'take', task, expected: (await f.thread(task)).basis.task!.expected })).result.key as string;
  const report = async (task: string) => { const sortie = await take(task); return (await f.apply('fixture-codex', { operation: 'report', task, expected: (await f.thread(task)).basis.task!.expected, sortie, summary: 'Delivered.', evidence: [{ reference: 'fixture', observation: 'Observed.' }] })).result.key as string; };
  const reported = await report(tasks[0]!);
  await f.apply('commander', { operation: 'assess', task: tasks[0]!, expected: (await f.thread(tasks[0]!)).basis.task!.expected, report: reported, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'fixture', observation: 'Counterexample: nothing changed.\nRuled out by reading the result.' }] });
  await report(tasks[1]!);
  await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which scope should be reserved for this observation?', options: ['Installation only', 'Whole first use'], respondent: 'commander', affects: [], supersedes: null });
  await f.apply('fixture-codex', { operation: 'hold', thread: tasks[2]!, seconds: 60, reason: 'Wait for the gate' });
  const waiting = tasks[3]!;
  const waitingSortie = await take(waiting);
  await f.apply('fixture-codex', { operation: 'wait', task: waiting, expected: (await f.thread(waiting)).basis.task!.expected, sortie: waitingSortie, reason: 'Need a reading.', resume_when: 'The other service needs a new reading.', uncertain: false, commit: null });
  await f.apply('fixture-codex', { operation: 'promise', thread, source: source.event, body: 'Keep the dashboard readable on a phone.', deadline: '2026-12-01T00:00:00Z', outcome_kind: null, outcome_reference: null, outcome_phase: null });
  await f.apply('fixture-codex', { operation: 'promise', thread: notes, source: notesSource.event, body: 'Refresh the meeting notes after the next merge.', deadline: '2099-01-01T00:00:00Z', outcome_kind: null, outcome_reference: null, outcome_phase: null });
  await f.apply('fixture-codex', { operation: 'promise', thread, source: source.event, body: 'A withdrawn promise that Home must not show.', deadline: '2099-02-01T00:00:00Z', outcome_kind: null, outcome_reference: null, outcome_phase: null });
  const withdrawn = (await f.state()).promises!.find(p => p.body.startsWith('A withdrawn promise'))!;
  await f.apply('fixture-codex', { operation: 'resolve_promise', thread, promise: withdrawn.id, evidence: null, reason: 'Withdrawn for this check.' });
  mkdirSync(join(f.store, 'runtime/current'), { recursive: true });
  writeFileSync(join(f.store, 'runtime/current/revision'), 'a'.repeat(40));
  await enter(page, f);
  return { thread, notes, missions, tasks, waiting };
}

test('phone home shows decisions, promises, blocked work, recent change and goals by default and folds internal details', async ({ browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  try {
    const { notes, waiting, tasks } = await homeFixture(f, page);
    const home = (await f.state()).home!;
    await expect(page.getByRole('button', { name: 'Open goals and conversations', exact: true })).toBeVisible();
    const main = page.locator('main.workspace');
    await expect(main.locator('[data-decision]')).toContainText('Which scope should be reserved for this observation?');
    const promises = main.getByRole('region', { name: 'Promises', exact: true });
    await expect(promises.locator('[data-overdue="true"]')).toContainText('Overdue');
    await expect(promises.locator('[data-promise]')).toHaveCount(2);
    await expect(promises.locator('[data-promise]').filter({ hasText: 'Refresh the meeting notes' })).toHaveAttribute('data-overdue', 'false');
    await expect(main.locator('[data-recent-change]')).toContainText('Recently changed:');
    await expect(main.locator('[data-recent-change]')).toContainText('Phone reads at a glance work 1');
    const blocked = main.getByRole('region', { name: 'Blocked and waiting', exact: true });
    await expect(blocked.locator('[data-blocked]')).toHaveCount(2);
    await expect(blocked.locator(`[data-blocked="${waiting}"]`)).toContainText('Waiting');
    await expect(blocked.locator(`[data-blocked="${waiting}"]`)).toContainText('The other service needs a new reading.');
    await expect(blocked).not.toContainText('Need a reading.');
    await expect(blocked).toContainText('Wait for the gate');
    await expect(main.locator('[data-decision]')).toBeInViewport();
    await main.locator('[data-workers] summary').click();
    await expect(main.locator('[data-workers]')).toContainText('Last check');
    await main.locator('[data-workers] summary').click();
    const requests = main.locator('[data-requests]');
    await expect(requests).toHaveCount(0); // main has promised it
    await f.apply('commander', { operation: 'comment', thread: notes, body: 'Also the March notes.' });
    await requests.locator('summary').click();
    await expect(requests.locator('a', { hasText: 'Refresh the meeting notes' })).toBeVisible();
    await requests.locator('summary').click();
    await expect(blocked.locator('[data-blocked]').filter({ hasText: 'On hold' })).toBeVisible();
    // Every home row links to its own conversation, including one that no decision, question or
    // machine selection would otherwise bring into the first read.
    const notePromise = home.promises.find(p => p.body.startsWith('Refresh the meeting notes'))!;
    expect(notePromise.thread).toBe(notes);
    const noteLink = promises.locator(`[data-promise="${notePromise.id}"] a`);
    await expect(noteLink).toBeVisible();
    expect(await noteLink.getAttribute('href')).toContain(notes);
    const overduePromise = home.promises.find(p => p.overdue)!;
    expect(await promises.locator(`[data-promise="${overduePromise.id}"] a`).getAttribute('href')).toContain(overduePromise.thread);
    for (const row of home.blocked) {
      expect(row.thread).toBeTruthy();
      expect(await blocked.locator(`[data-blocked="${row.task}"] a`).getAttribute('href')).toContain(row.thread!);
    }
    await expect(main.locator('[data-recent-change] a')).toBeVisible();
    expect(await main.locator('[data-recent-change] a').getAttribute('href')).toContain(home.recent!.thread!);
    await expect(main.locator('[data-goal]')).toHaveCount(5);
    await expect(main.locator('[data-goal] [data-last]').first()).toContainText(/accepted/);
    const snapshot = await main.evaluate(el => {
      const nodes = [...el.querySelectorAll('p, h2, h3, li, article, button, a, time, summary, label, input, textarea, details')].filter(node => {
        const r = node.getBoundingClientRect(); const s = getComputedStyle(node);
        return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && r.top < innerHeight;
      });
      return { visibleNodes: nodes.length, lines: (el as HTMLElement).innerText.split('\n').map(line => line.trim()).filter(Boolean) };
    });
    writeFileSync(info.outputPath('home-default-390.json'), JSON.stringify(snapshot, null, 2));
    await page.screenshot({ path: info.outputPath('home-default-390.png') });
    await expect(main.locator('[data-build-details]')).not.toHaveAttribute('open');
    await expect(main.getByText(/Accepted does not mean installed/)).toBeHidden();
    await expect(main.locator('[data-work-details]').first()).not.toHaveAttribute('open');
    const text = await main.innerText();
    expect(text).not.toContain('A withdrawn promise that Home must not show.');
    expect((await main.locator('[data-goal]').allInnerTexts()).join(' ')).not.toContain('The other service needs a new reading.');
    const waitingMission = (await f.state()).goals.find(g => g.work.some(w => w.task === waiting))!.mission;
    await main.locator(`[data-goal="${waitingMission}"] [data-work-details] summary`).click();
    await expect(main.locator(`[data-goal="${waitingMission}"] [data-turn="${waiting}"]`)).toBeVisible();
    await expect(main.locator(`[data-goal="${waitingMission}"] [data-work-details]`)).toContainText('waiting on a condition');
    await main.locator('[data-build-details] summary').click();
    await expect(main.getByText(/Accepted does not mean installed/)).toBeVisible();
    expect(home.promises).toHaveLength(2);
    expect((await f.state()).promises!.filter(p => p.status === 'withdrawn')).toHaveLength(1);
    expect(home.blocked).toHaveLength(2);
    expect(home.goals).toHaveLength(5);
    expect(home.recent?.title).toBe('Phone reads at a glance work 1');
    const look = f.look();
    expect(look).toContain('promises open 2 overdue 1');
    expect(look).toContain('blocked 2');
    expect(look).toContain('blocked on_hold');
    expect(look).toContain(home.recent!.title);
    expect(look).toContain('The other service needs a new reading.');
    expect(look).not.toContain('Need a reading.');
    expect(look).not.toContain('Accepted does not mean installed');
    await page.getByRole('button', { name: 'Open goals and conversations', exact: true }).click();
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expect(page.locator('main h3.area')).toHaveText(['대화', '화이트보드', '중대']);
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await expect(page.locator('.side')).toContainText('화이트보드');
    const reported = tasks[1]!;
    const asked = await f.apply('fixture-codex', { operation: 'question', thread: reported, basis: (await f.thread(reported)).basis, body: 'Install or hold this report?', options: ['Install 0123456789abcdef0123456789abcdef01234567', 'Hold'], respondent: 'commander', affects: [], supersedes: null });
    await f.apply('commander', { operation: 'answer', thread: reported, question: asked.key, basis: asked.result.response_basis, body: 'Hold' });
    await page.reload();
    await expect(page.locator('main.workspace')).toBeVisible();
    const mission = (await f.state()).goals.find(g => g.work.some(w => w.task === reported))!.mission;
    const card = page.locator(`main [data-goal="${mission}"]`);
    await card.locator('[data-work-details] summary').click();
    const row = card.locator(`[data-turn="${reported}"]`);
    await expect(row).toContainText('on hold awaiting judgment');
    await expect(row).not.toContainText('waiting for a worker');
  } finally { await context.close(); await f.close(); }
});

test('phone home shows missing company lead, WIP limit and standing checks as visible status lines', async ({ page }, info) => {
  const at = '2026-12-18T00:00:00.000Z';
  const state = {
    schema: 'ac.workspace.v3', actor: 'commander', waiting: [], sessions: [], grants: [], commissions: [], questions: [], decisions: [], interpretations: [], frames: [], threads: [], goals: [], links: [],
    repositories: [{ slug: 'ac', remote: null, actor: 'upgrade', reason: 'Home', recorded_at: at, checkout: true, areas: [] }],
    boards: { no_area: { goals: 0, threads: 0 }, list: [{ key: 'area:ac:company', kind: 'area', repository: 'ac', title: '중대', threads: [], goals: [], readings: ['deployment'] }] },
    comments: [], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] }, delivery: { attempts: [], receivers: [], pending: [] },
    wip: { max_open_goals: 5, open_goals: 5, full: true }, retro: { time_kst: '09:00', period_hours: 24, latest: null },
    journal: { schema: 'ac.journal.v1', store: 'test-only', observed_at: at, missions: [], tasks: [] },
    home: { promises: [], recent: null, goals: [], blocked: [], stalled: { main_missing: true, wip_full: true, wip_open: 5, wip_limit: 5, conditions_attention: 2, conditions_unknown: 1, conditions_board: 'area:ac:company', attention: ['red main · merges frozen', `mutation report · ${'one check says much more than a phone line can hold '.repeat(4)}`] }, installed: { rev: 'a'.repeat(40), confirmed: true } },
  };
  await page.route('**/api/state', route => route.request().headers()['ac-view'] === 'first' ? route.fulfill({ json: { view: 'first', written: 0, ...state } }) : route.fulfill({ json: state }));
  await page.route('**/api/identity', route => route.fulfill({ status: 404 }));
  await page.route('**/*', async route => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/agent-company/api/')) return route.fallback();
    const path = url.pathname.slice('/agent-company/'.length);
    return route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') ? path : 'index.html') });
  });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('https://stalls.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('test-key');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const main = page.locator('main.workspace');
  await expect(main.locator('[data-stall="main"]')).toContainText('No company lead is connected. Your message stays on the board until an owner connects.');
  await expect(main.locator('[data-stall="wip"]')).toContainText('Goal limit reached (5 of 5).');
  await expect(main.locator('[data-stall="conditions"]')).toContainText('2 checks need attention · 1 checks unknown');
  await expect(main.locator('[data-stall="conditions"]')).toContainText('red main · merges frozen');
  const checks = main.locator('[data-stall="conditions"] .check');
  await expect(checks).toHaveCount(2);
  for (const check of await checks.all()) expect((await check.boundingBox())!.height).toBeLessThan(30);
  expect(await checks.nth(1).evaluate(el => el.scrollWidth > el.clientWidth && getComputedStyle(el).textOverflow)).toBe('ellipsis');
  await expect(main.locator('[data-stall="conditions"] a')).toHaveAttribute('href', /area%3Aac%3Acompany|area:ac:company/);
  await expect(main.locator('[data-build-details]')).toHaveCount(0);
  await page.screenshot({ path: info.outputPath('home-stalled-390.png') });
});

type ScopedRead = { view: string; scope: string; refresh: string; status: number };

async function scopedGoal(f: Fixture, page: Page) {
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll(); await f.frame(thread);
  const source = (await f.state()).comments[0].source;
  const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'Original installation mission', intent: 'Own installation failures.', source, reason: 'Interpret the original request' })).result.object as string;
  await f.apply('commander', { operation: 'place_goal', mission, area: 'board', previous: null, reason: 'Short navigation label.', mission_revision: 1, display_title: 'First use works' });
  const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
  return { mission, task };
}

async function oldMatters(f: Fixture, from: number, count: number) {
  for (let n = from; n < from + count; n++) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Old matter ${n} ${'history '.repeat(1500)}`, session: null });
}

async function stateBytes(page: Page, f: Fixture, headers: Record<string, string>) {
  const response = await page.request.get(`${f.origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${f.token}`, 'Accept-Encoding': 'identity', ...headers } });
  expect(response.status()).toBe(200);
  return (await response.body()).length;
}

test('a phone opens a goal and its conversation by that board alone on a slow line, with no reconnect while the board is prepared', async ({ browser }, info) => {
  test.setTimeout(150000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    const setup = await phone.newPage();
    await f.connect(setup);
    const { mission, task } = await scopedGoal(f, setup);
    await setup.close();
    await oldMatters(f, 0, 12);
    const key = `mission:${mission}`;
    const scoped = { 'AC-View': 'board', 'AC-Refresh': '1', 'AC-Scope': key };
    const page = await phone.newPage();
    const names = 12 * 250, small = await stateBytes(page, f, scoped), whole = await stateBytes(page, f, { 'AC-View': 'board' });
    await oldMatters(f, 12, 12);
    expect(await stateBytes(page, f, scoped)).toBeLessThanOrEqual(small * 1.02 + names);
    expect(await stateBytes(page, f, { 'AC-View': 'board' })).toBeGreaterThan(whole * 1.5);
    expect(small * 3).toBeLessThan(whole);

    const reads: ScopedRead[] = [];
    page.on('request', request => { if (request.url().endsWith('/api/state')) { const h = request.headers(); reads.push({ view: h['ac-view'] ?? 'full', scope: h['ac-scope'] ?? '', refresh: h['ac-refresh'] ?? '', status: 0 }); } });
    let building = 2, firstBuilding = 1;
    await page.route('**/api/state', async route => {
      const headers = route.request().headers();
      if (headers['ac-view'] === 'first' && headers['ac-wait'] === 'bounded' && firstBuilding > 0) { firstBuilding--; return route.fulfill({ status: 503, headers: { 'Retry-After': '3' }, json: { building: true, error: 'still building' } }); }
      if (headers['ac-scope'] && building > 0) { building--; return route.fulfill({ status: 503, headers: { 'Retry-After': '1' }, json: { building: true, error: 'still building' } }); }
      await route.continue();
    });
    const cdp = await phone.newCDPSession(page);
    await cdp.send('Network.enable');
    await cdp.send('Network.emulateNetworkConditions', { offline: false, latency: 300, downloadThroughput: 128 * 1024, uploadThroughput: 64 * 1024 });
    await page.addInitScript(() => {
      const seen: string[] = []; (window as unknown as { seen: string[] }).seen = seen;
      new MutationObserver(() => {
        if (document.querySelector('.stale-bar')) seen.push('reconnecting');
        if (document.getElementById('workspace-access') || document.querySelector('input[aria-label="Access key"], label input[type="password"]')) seen.push('login');
        if ([...document.querySelectorAll('button')].some(b => b.textContent?.trim() === 'Reconnect')) seen.push('reconnect');
      }).observe(document, { subtree: true, childList: true, characterData: true });
    });
    await page.goto(`${f.origin}/agent-company/`);
    await page.getByLabel('Access key', { exact: true }).fill(f.token);
    await page.evaluate(() => document.body.append(document.createElement('i')));
    await expect.poll(() => page.evaluate(() => (window as unknown as { seen: string[] }).seen.includes('login'))).toBe(true);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect.poll(() => firstBuilding, { timeout: 30000 }).toBe(0);
    await expect(page.getByLabel('Access key', { exact: true })).toHaveCount(0);
    await expect(page.getByRole('status').filter({ hasText: 'Open goals and conversations' })).toBeVisible({ timeout: 30000 });
    await page.evaluate(() => { (window as unknown as { seen: string[] }).seen.length = 0; });

    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link').filter({ hasText: /First use works$/ }).first().tap();
    await expect(page.getByRole('heading', { level: 1, name: 'First use works', exact: true })).toBeVisible({ timeout: 30000 });
    await page.getByRole('button', { name: /Observe the installation journey/ }).first().tap();
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await expect(pane).toBeVisible({ timeout: 30000 });
    await f.apply('fixture-codex', { operation: 'comment', thread: task, body: 'An update while the phone reads.' });
    await expect(pane).toContainText('An update while the phone reads.', { timeout: 30000 });
    await pane.getByRole('textbox', { name: 'Message', exact: true }).fill('A reply from the phone.');
    await pane.getByRole('button', { name: 'Send', exact: true }).tap();
    await expect(pane).toContainText('A reply from the phone.', { timeout: 30000 });
    await page.screenshot({ path: info.outputPath('phone-scope-390x844.png') });

    expect(building).toBe(0);
    expect(reads.filter(r => r.view === 'board' && !r.scope), `whole-board reads: ${JSON.stringify(reads)}`).toEqual([]);
    expect(await page.evaluate(() => (window as unknown as { seen: string[] }).seen)).toEqual([]);
    // Search needs every conversation: on one board it reads the whole board once before it answers.
    await pane.getByRole('button', { name: 'Close conversation', exact: true }).tap();
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    const before = reads.length;
    await page.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('Old matter 7');
    await expect(page.getByRole('region', { name: 'Matching conversations', exact: true }).getByRole('link').first()).toContainText('Old matter 7', { timeout: 60000 });
    expect(reads.slice(before).filter(r => r.view === 'board' && !r.refresh).length).toBe(1);
    expect(reads.filter(r => r.scope).every(r => r.scope === key && r.refresh === '1')).toBe(true);
  } finally { await phone.close(); await f.close(); }
});

test('Home on a phone drops a board read still on its way', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    const setup = await phone.newPage();
    await f.connect(setup);
    await scopedGoal(f, setup);
    await setup.close();
    const page = await phone.newPage();
    let release: () => void = () => {};
    const held = new Promise<void>(resolve => { release = resolve; });
    let scoped = 0;
    await page.route('**/api/state', async route => { if (route.request().headers()['ac-scope']) { scoped++; await held; } await route.continue().catch(() => {}); });
    await page.goto(`${f.origin}/agent-company/`);
    await page.getByLabel('Access key', { exact: true }).fill(f.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    const firstView = page.getByRole('status').filter({ hasText: 'Open goals and conversations' });
    await expect(firstView).toBeVisible();
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link').filter({ hasText: /First use works$/ }).first().tap();
    await expect.poll(() => scoped).toBe(1);
    await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).tap();
    release();
    await page.waitForTimeout(1500);
    await expect(firstView).toBeVisible();
    await expect(page.getByRole('heading', { level: 1, name: 'First use works', exact: true })).toHaveCount(0);
    await expect(page.getByLabel('Access key', { exact: true })).toHaveCount(0);
  } finally { await phone.close(); await f.close(); }
});

test('a goal whose checked work changed shows both states and the sampled hold reason on phone and desktop', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Show progress and say who can release a blocked shipment.', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const source = (await f.state()).comments.find(c => c.thread === thread && c.actor === 'commander')!.source;
    const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'Restore service', intent: 'Track readiness and the person who can act.', source, reason: 'Readiness check.' })).result.object as string;
    const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title: 'Restore the checkout service', requirements: '1. The board shows the blocker and its evidence.', consumer: 'commander', session: null })).result.object as string;
    await f.stop();
    const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    try {
      const now = Math.floor(Date.now() / 1000);
      const at = new Date(now * 1000).toISOString();
      db.exec("DELETE FROM workspace_schedule_runs WHERE device='goal-premortem'; DELETE FROM workspace_schedules WHERE device='goal-premortem'");
      db.prepare("INSERT INTO workspace_schedules VALUES ('goal-premortem',10800,?,?,?,?)").run(now + 10800, now, now, 'Sampled goals');
      const sample = {
        at,
        goals: { [mission]: { open: {} } },
        checks: { s1: { goal: mission, task, state: 'paused', since: new Date((now - 14400) * 1000).toISOString(), next: 'Respect the recorded wait and check its release', pause: { hold: 'Awaiting finance approval', by: 'fixture-codex' }, latest_main_comment: null } },
        reports: {},
        departures: {},
      };
      db.prepare("INSERT INTO workspace_schedule_runs VALUES('goal-premortem',?,?,?,?)").run(now, now, now, JSON.stringify(sample));
    } finally { db.close(); }
    await f.restart();
    await f.connect(page);
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: width === 390 ? 844 : 800 });
      await page.goto(`${f.origin}/agent-company/`);
      const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
      const card = goals.locator(`[data-goal="${mission}"]`);
      const check = card.locator('[data-check]');
      await expect(check).toHaveAttribute('data-check', 'changed');
      await expect(check).toContainText('Work changed since check');
      await expect(check).toContainText('1 current task not covered');
      await expect(check).toContainText('1 paused on a recorded wait');
      await expect(check).toContainText('sampled');
      await card.locator('details summary').first().click();
      const item = card.locator(`[data-check-item="${task}"]`);
      await expect(item).toContainText('last check: paused');
      await expect(item).toContainText('held by main: Awaiting finance approval');
      await expect(item).toContainText('advice then: Respect the recorded wait and check its release');
      await expect(item.locator('[data-check-changed]')).toHaveText('changed since this check');
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    }
  } finally { await f.close(); }
});

test('a failed scheduled check reads as uncertain without the previous sample on phone and desktop', async ({ browser }) => {
  test.setTimeout(120000);
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Track the release readiness.', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const source = (await f.state()).comments.find(c => c.thread === thread && c.actor === 'commander')!.source;
    const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'Release readiness', intent: 'Track readiness.', source, reason: 'Readiness check.' })).result.object as string;
    const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title: 'Restore readiness', requirements: '1. Check readiness.', consumer: 'fixture-claude', session: null })).result.object as string;
    const run = async (due: number, corrupt = false) => {
      await f.stop();
      const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
      try {
        db.prepare("INSERT INTO workspace_schedules(device,interval_seconds,next_due_at) VALUES('goal-premortem',10800,?) ON CONFLICT(device) DO UPDATE SET next_due_at=excluded.next_due_at").run(due);
        if (corrupt) db.prepare("UPDATE tasks SET document=json_set(document,'$.state.phase','reported','$.latest_report',null) WHERE id=?").run(task);
      } finally { db.close(); }
      await f.restart();
      await expect.poll(() => {
        const check = new DatabaseSync(join(f.store, 'journal.sqlite3'));
        try {
          const row = check.prepare("SELECT finished_at, result FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=?").get(due) as { finished_at: number | null; result: string | null } | undefined;
          return row?.finished_at ? row.result ?? '' : '';
        } finally { check.close(); }
      }, { timeout: 20000 }).toContain(corrupt ? '"failed"' : '"goals"');
    };
    await run(1);
    await run(2);
    const before = ((await f.state()) as any).home.goals.find((g: any) => g.mission === mission)!.check;
    expect(before.state).not.toBe('uncertain');
    await run(3, true);
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    await f.connect(page);
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: width === 390 ? 844 : 800 });
      await page.goto(`${f.origin}/agent-company/`);
      const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
      const card = goals.locator(`[data-goal="${mission}"]`);
      const check = card.locator('[data-check]');
      await expect(check).toHaveAttribute('data-check', 'uncertain');
      await expect(check).toContainText('Last check failed or unfinished');
      await expect(check).toContainText('no completed sample');
      await expect(check).not.toContainText('Nothing unfinished');
      await expect(check).not.toContainText('sampled');
      await card.locator('details summary').first().click();
      await expect(card).not.toContainText('advice then');
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    }
  } finally { await f.close(); }
});

test('the last check keeps every hold accessible without calling a progress check a stall', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start();
    const lead = 'fixture-codex';
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Check the shipments.', session: lead })).result.thread as string;
    await f.enroll();
    const source = (await f.state()).comments.find(c => c.thread === thread && c.actor === 'commander')!.source;
    const goal = async (title: string) => (await f.apply(lead, { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title, intent: 'Track deliveries.', source, reason: 'Check shipments.' })).result.object as string;
    const work = async (mission: string, title: string) => (await f.apply(lead, { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title, requirements: '1. Delivery confirmed.', consumer: 'commander', session: lead })).result.object as string;
    const busy = await goal('Six shipments');
    for (let n = 1; n <= 6; n++) {
      const task = await work(busy, 'Parcel ' + n);
      await f.apply(lead, { operation: 'hold', thread: task, seconds: 300, reason: 'Waiting for approval ' + n });
    }
    const running = await goal('Long delivery');
    const task = await work(running, 'Carry the parcel');
    await f.apply(lead, { operation: 'take', task, expected: (await f.thread(task)).basis.task!.expected });

    for (const due of [10800, 21600]) {
      await f.stop();
      const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
      try {
        if (due === 10800) db.prepare("UPDATE tasks SET document=json_set(document,'$.sorties[0].recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-4 hours')) WHERE id=?").run(task);
        else db.exec("UPDATE workspace_schedule_runs SET result=json_set(result,'$.at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-4 hours')) WHERE device='goal-premortem'");
        db.prepare("UPDATE workspace_schedules SET next_due_at=? WHERE device='goal-premortem'").run(due);
        await f.restart();
        await expect.poll(() => db.prepare("SELECT 1 FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=? AND finished_at IS NOT NULL").get(due)).toBeTruthy();
      } finally { db.close(); }
    }
    const fresh = await goal('After the last check');
    await work(fresh, 'New delivery');
    for (const width of [390, 1280]) {
      const phone = width === 390;
      const page = await browser.newPage({ viewport: { width, height: phone ? 844 : 800 }, isMobile: phone, hasTouch: phone });
      try {
        const reads = recordState(page);
        await f.openAuthenticated(page);
        const card = (mission: string) => page.locator('main [data-goal="' + mission + '"]');
        await expect(card(fresh).locator('[data-check]')).toHaveText('Not checked yet · no sample');
        await expect(card(running).locator('[data-check]')).toContainText('Follow-up needed');
        await expect(card(running).locator('[data-check]')).toContainText('1 past 3h');
        await expect(card(busy).locator('[data-check]')).toContainText('6 paused on a recorded wait');
        await card(running).locator('[data-work-details] > summary').click();
        await expect(card(running).locator('[data-work-details]')).toContainText('main · working · Carry the parcel');
        await card(busy).locator('[data-work-details] > summary').click();
        const extra = card(busy).locator('[data-other-checks]');
        await expect(card(busy).locator('[data-check-item]')).toHaveCount(4);
        await extra.locator('summary').click();
        await expect(card(busy).locator('[data-check-item]')).toHaveCount(6);
        const row = extra.locator('p').first();
        const number = (await row.innerText()).match(/Parcel (\d+)/)![1];
        await expect(row).toContainText('held by main: Waiting for approval ' + number);
        await expect(row).toContainText('next: Respect the recorded wait and check its release');
        await expect(row.locator('[data-check-changed]')).toHaveCount(0);
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
        if (phone) await expectState(reads, 'first');
        await row.getByRole('link', { name: 'evidence ↗' }).click();
        await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('Parcel ' + number);
      } finally { await page.close(); }
    }
  } finally { await f.close(); }
});

test('phone and desktop home show why main cannot receive and the action while messages wait', async ({ browser }, info) => {
  const at = '2026-12-19T00:00:00.000Z';
  const state = {
    schema: 'ac.workspace.v3', actor: 'commander', waiting: [], sessions: [], grants: [], commissions: [], questions: [], decisions: [], interpretations: [], frames: [], threads: [], goals: [], links: [],
    repositories: [{ slug: 'ac', remote: null, actor: 'upgrade', reason: 'Home', recorded_at: at, checkout: true, areas: [] }],
    boards: { no_area: { goals: 0, threads: 0 }, list: [] },
    comments: [], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] }, delivery: { attempts: [], receivers: [], pending: [] },
    wip: { max_open_goals: 5, open_goals: 0, full: false }, retro: { time_kst: '09:00', period_hours: 24, latest: null },
    journal: { schema: 'ac.journal.v1', store: 'test-only', observed_at: at, missions: [], tasks: [] },
    home: { promises: [], recent: null, goals: [], blocked: [], stalled: { main_missing: false, main_receiver: { session: 'main', receiver: 'approximate', label: 'Waiting: overlord is not certain which session the pane runs', detail: 'shared codex window', action: 'Reopen this session exactly with the relieve skill (same thread, no shared writer, configured title), or read pending messages with ac workspace show and acknowledge each with ac workspace apply', pending: 50, observed_at: at }, wip_full: false, wip_open: 0, wip_limit: 5, conditions_attention: 0, conditions_unknown: 0, conditions_board: null }, installed: null },
  };
  for (const width of [390, 1280]) {
    const context = await browser.newContext({ viewport: { width, height: 900 } });
    const page = await context.newPage();
    try {
      await page.route('**/api/state', route => route.request().headers()['ac-view'] === 'first' ? route.fulfill({ json: { view: 'first', written: 0, ...state } }) : route.fulfill({ json: state }));
      await page.route('**/api/identity', route => route.fulfill({ status: 404 }));
      await page.route('**/*', async route => {
        const url = new URL(route.request().url());
        if (url.pathname.startsWith('/agent-company/api/')) return route.fallback();
        const path = url.pathname.slice('/agent-company/'.length);
        return route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') || path === 'theme-init.js' ? path : 'index.html') });
      });
      await page.goto('https://mainreach.test/agent-company/');
      await page.getByLabel('Access key', { exact: true }).fill('test-key');
      await page.getByRole('button', { name: 'Connect', exact: true }).click();
      const notice = page.locator('main.workspace').locator('[data-stall="main-receiver"]');
      await expect(notice).toBeVisible();
      await expect(notice).toContainText('Waiting: overlord is not certain which session the pane runs · shared codex window');
      await expect(notice).toContainText('50 messages wait');
      await expect(notice).toContainText('Reopen this session exactly with the relieve skill');
      await expect(notice).toContainText('ac workspace show');
      const fits = await notice.evaluate(el => {
        const box = el.getBoundingClientRect();
        return box.width > 0 && box.height > 0 && el.scrollWidth <= el.clientWidth + 1 && box.right <= innerWidth + 1 && box.left >= -1;
      });
      expect(fits, `${width}px`).toBe(true);
      await page.screenshot({ path: info.outputPath(`home-main-receiver-${width}.png`) });
    } finally { await context.close(); }
  }
});

const handset = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };

/** Two goals with one task each, and a question to the commander in each task's conversation. */
async function twoGoals(f: Fixture, browser: Browser) {
  await f.start();
  const desk = await browser.newPage();
  await f.connect(desk);
  const thread = await f.say(desk, 'Make first use work without my help.');
  await f.enroll();
  await desk.close();
  const source = (await f.state()).comments[0].source;
  const goal = async (name: string) => {
    const mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: `${name} works`, intent: 'Own installation failures.', source, reason: 'Interpret the original request' })).result.object as string;
    await f.apply('commander', { operation: 'place_goal', mission, area: 'board', previous: null, reason: 'Short navigation label.', mission_revision: 1, display_title: `${name} works` });
    const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title: `Observe ${name}`, requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
    await f.apply('fixture-codex', { operation: 'question', thread: task, basis: (await f.thread(task)).basis, body: `Which day for ${name}?`, options: ['Friday'], respondent: 'commander', affects: [], supersedes: null });
    return { mission, task };
  };
  return { alpha: await goal('Alpha'), beta: await goal('Beta') };
}

const views = (page: Page) => page.getByRole('toolbar', { name: 'Views', exact: true });
const firstView = (page: Page) => page.getByRole('status').filter({ hasText: 'Open goals and conversations' });
const heading = (page: Page, name: string) => page.getByRole('heading', { level: 1, name, exact: true });
const pane = (page: Page) => page.getByRole('complementary', { name: 'Selected conversation', exact: true });
const loading = (page: Page) => page.locator('[data-notice="workspace-tap-loading"]');
const key = (page: Page) => page.getByLabel('Access key', { exact: true });
async function menuTo(page: Page, name: RegExp) {
  await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
  await page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link').filter({ hasText: name }).first().tap();
}
/** Holds reads of one board until released. */
async function holdScope(page: Page, scope: string) {
  let release: () => void = () => {}, asked = 0;
  const held = new Promise<void>(resolve => { release = resolve; });
  await page.route('**/api/state', async route => { if (route.request().headers()['ac-scope'] === scope) { asked++; await held; } await route.fallback().catch(() => {}); });
  return { release, asked: () => asked };
}
async function watch(page: Page, selector: string) {
  await page.evaluate(selector => {
    const seen = window as unknown as { seen: boolean }; seen.seen = false;
    const look = () => { if (document.querySelector(selector)) seen.seen = true; };
    look(); new MutationObserver(look).observe(document, { subtree: true, childList: true });
  }, selector);
  return () => page.evaluate(() => (window as unknown as { seen: boolean }).seen);
}

test('Back from another goal waits for the first goal and then shows its conversation', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    const page = await context.newPage();
    await f.openAuthenticated(page);
    await menuTo(page, /Alpha works$/);
    await expect(heading(page, 'Alpha works')).toBeVisible();
    await page.getByRole('button', { name: /Observe Alpha/ }).first().tap();
    await expect(pane(page)).toContainText('Which day for Alpha?');
    await menuTo(page, /Beta works$/);
    await expect(heading(page, 'Beta works')).toBeVisible();
    await expect(pane(page)).toHaveCount(0);
    const read = await holdScope(page, `mission:${alpha.mission}`);
    const lost = await watch(page, '[data-notice="workspace-not-found"]');
    await page.goBack();
    await expect.poll(read.asked).toBeGreaterThan(0);
    await expect(loading(page)).toBeVisible();
    await expect(heading(page, 'Beta works')).toBeVisible();
    read.release();
    await expect(pane(page)).toContainText('Which day for Alpha?');
    expect(page.url()).toContain(encodeURIComponent(alpha.task));
    expect(await lost()).toBe(false);
  } finally { await context.close(); await f.close(); }
});

test('Home after a deep link never asks for a key the phone already has, even when its read fails', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    const page = await context.newPage();
    await f.openAuthenticated(page, `/agent-company/ac/${encodeURIComponent(`mission:${alpha.mission}`)}`);
    await expect(heading(page, 'Alpha works')).toBeVisible();
    const asked = await watch(page, 'form.connect');
    // The headers arrive long before the body.
    const cdp = await context.newCDPSession(page);
    await cdp.send('Network.enable');
    await cdp.send('Network.emulateNetworkConditions', { offline: false, latency: 0, downloadThroughput: 3 * 1024, uploadThroughput: 64 * 1024 });
    await views(page).getByRole('button', { name: 'Home', exact: true }).tap();
    await expect(firstView(page)).toBeVisible({ timeout: 30000 });
    expect(await asked()).toBe(false);
    await cdp.send('Network.emulateNetworkConditions', { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
    await f.openAuthenticated(page, `/agent-company/ac/${encodeURIComponent(`mission:${alpha.mission}`)}`);
    await expect(heading(page, 'Alpha works')).toBeVisible();
    const again = await watch(page, 'form.connect');
    await page.route('**/api/state', route => route.fulfill({ status: 500, body: '{}' }));
    await views(page).getByRole('button', { name: 'Home', exact: true }).tap();
    await expect(page.getByRole('button', { name: 'Reconnect', exact: true })).toBeVisible();
    await page.unroute('**/api/state');
    await page.getByRole('button', { name: 'Reconnect', exact: true }).tap();
    await expect(firstView(page)).toBeVisible();
    expect(await again()).toBe(false);
    // A refused key does bring the form.
    await page.route('**/api/state', route => route.fulfill({ status: 401, body: '{}' }));
    await wake(page);
    await expect(key(page)).toBeVisible();
  } finally { await context.close(); await f.close(); }
});

test('a later tap on the first view replaces a conversation still loading, and Home is never drawn from one board', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    const page = await context.newPage();
    await f.openAuthenticated(page);
    const card = (name: string) => page.locator('[data-decision]').filter({ hasText: `Which day for ${name}?` });
    const answer = (name: string) => card(name).getByRole('button', { name: 'Answer in the conversation ↗', exact: true });
    const read = await holdScope(page, `mission:${alpha.mission}`);
    const unfold = (name: string) => card(name).getByRole('link', { name: 'Open decision' }).tap();
    await unfold('Alpha');
    await answer('Alpha').tap();
    await expect.poll(read.asked).toBe(1);
    await expect(loading(page)).toBeVisible();
    await unfold('Beta');
    await expect(answer('Beta')).toBeVisible();
    await expect(loading(page)).toHaveCount(0);
    read.release();
    await wake(page);
    await page.waitForTimeout(1000);
    await expect(firstView(page)).toBeVisible();
    await expect(pane(page)).toHaveCount(0);
    await expect(answer('Beta')).toBeVisible();
    await expect(page.getByText('No work assigned')).toHaveCount(0);
    // The conversation opened from the first view covers the first view, not a Home drawn from one board.
    await answer('Beta').tap();
    await expect(pane(page)).toContainText('Which day for Beta?');
    await expect(page.getByText('No work assigned')).toHaveCount(0);
    await expect(firstView(page)).toHaveCount(1);
  } finally { await context.close(); await f.close(); }
});

test('a tap that waits for a read says so at once, on the first view and inside a goal', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    const page = await context.newPage();
    await f.openAuthenticated(page);
    await expect(firstView(page)).toBeVisible();
    await expect(loading(page)).toHaveCount(0);
    const first = await holdScope(page, `mission:${alpha.mission}`);
    await menuTo(page, /Alpha works$/);
    await expect(loading(page)).toBeInViewport({ timeout: 1000 });
    await page.evaluate(() => { history.pushState({}, '', location.href); history.back(); });
    await expect(loading(page)).toHaveCount(0);
    await expect(firstView(page)).toHaveCount(1);
    await page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link').filter({ hasText: /Alpha works$/ }).first().tap();
    await expect(loading(page)).toBeInViewport({ timeout: 1000 });
    first.release();
    await expect(heading(page, 'Alpha works')).toBeVisible();
    await expect(loading(page)).toHaveCount(0);
    const second = await holdScope(page, `mission:${beta.mission}`);
    await menuTo(page, /Beta works$/);
    await expect(loading(page)).toBeInViewport({ timeout: 1000 });
    second.release();
    await expect(heading(page, 'Beta works')).toBeVisible();
    await expect(loading(page)).toHaveCount(0);
  } finally { await context.close(); await f.close(); }
});

async function hold(page: Page, matches: (headers: Record<string, string>) => boolean) {
  let release: () => void = () => {}, asked = 0;
  const held = new Promise<void>(resolve => { release = resolve; });
  await page.route('**/api/state', async route => { if (matches(route.request().headers())) { asked++; await held; } await route.fallback().catch(() => {}); });
  return { release, asked: () => asked };
}
const goalPath = (mission: string) => `/agent-company/ac/${encodeURIComponent(`mission:${mission}`)}`;

test('Back while Home is still opening returns to the goal', async ({ browser }) => {
  test.setTimeout(60000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    const page = await context.newPage();
    await f.openAuthenticated(page, goalPath(alpha.mission));
    await expect(heading(page, 'Alpha works')).toBeVisible();
    const home = await hold(page, headers => headers['ac-view'] === 'first');
    await views(page).getByRole('button', { name: 'Home', exact: true }).tap();
    await expect.poll(home.asked).toBeGreaterThan(0);
    await page.goBack();
    await expect(heading(page, 'Alpha works')).toBeVisible();
    home.release();
    await expect(loading(page)).toHaveCount(0);
    await expect(heading(page, 'Alpha works')).toBeVisible();
  } finally { await context.close(); await f.close(); }
});

test('Back while a reloaded goal is still opening shows the goal before it', async ({ browser }) => {
  test.setTimeout(60000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    const page = await context.newPage();
    await f.openAuthenticated(page);
    await menuTo(page, /Beta works$/);
    await expect(heading(page, 'Beta works')).toBeVisible();
    await menuTo(page, /Alpha works$/);
    await expect(heading(page, 'Alpha works')).toBeVisible();
    const read = await hold(page, headers => headers['ac-scope'] === `mission:${alpha.mission}`);
    await page.reload();
    await expect.poll(read.asked).toBeGreaterThan(0);
    await page.goBack();
    read.release();
    await expect(heading(page, 'Beta works')).toBeVisible();
    await expect(loading(page)).toHaveCount(0);
  } finally { await context.close(); await f.close(); }
});

test('Back to a conversation that moved to a goal opens it there', async ({ browser }) => {
  test.setTimeout(60000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    await twoGoals(f, browser);
    const thread = (await f.apply('commander', { operation: 'open', title: 'Observe Gamma', body: 'A matter that moved.', requirements: 'Retain the failed caller.', consumer: 'commander', session: null })).result.object as string;
    const page = await context.newPage();
    await f.openAuthenticated(page, '/agent-company/other');
    await expect(heading(page, 'Everything else')).toBeVisible();
    await expect(page.locator(`article[data-thread="${thread}"]`)).toHaveCount(0);
    await page.evaluate(thread => { history.pushState({}, '', `/agent-company/other/${thread}`); history.pushState({}, '', '/agent-company/other'); }, thread);
    const scopes: string[] = [];
    page.on('request', request => { if (request.url().endsWith('/api/state')) scopes.push(request.headers()['ac-scope'] ?? ''); });
    const lost = await watch(page, '[data-notice="workspace-not-found"]');
    await page.goBack();
    await expect(pane(page)).toContainText('A matter that moved.');
    expect(await lost()).toBe(false);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).tap();
    await expect(heading(page, 'Observe Gamma')).toBeVisible();
    await expect(page.locator(`article[data-thread="${thread}"]`)).toBeVisible();
    expect(scopes.at(-1)).not.toBe('other');
  } finally { await context.close(); await f.close(); }
});

test('Boards tapped after Links, Recent or Settings is the tap that counts', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    await twoGoals(f, browser);
    for (const name of ['Links', 'Recent', 'Settings']) {
      const page = await context.newPage();
      await f.openAuthenticated(page);
      await expect(firstView(page)).toBeVisible();
      const read = await hold(page, headers => headers['ac-view'] === 'board');
      const tab = (label: string) => views(page).getByRole('button', { name: label, exact: true });
      await tab(name).tap();
      await expect.poll(read.asked).toBeGreaterThan(0);
      const boards = page.getByRole('button', { name: 'Boards and decisions', exact: true });
      await boards.tap();
      if (await boards.getAttribute('aria-pressed') !== 'true') await boards.tap();
      read.release();
      await expect(page.locator('[data-notice="workspace-first-read"]')).toHaveCount(0);
      await page.waitForTimeout(300);
      await expect(boards, name).toHaveAttribute('aria-pressed', 'true');
      await expect(page.locator('section.links')).toHaveCount(0);
      await expect(page.locator('.company-settings')).toHaveCount(0);
      await page.close();
    }
  } finally { await context.close(); await f.close(); }
});

test('a phone reads the whole grounds of a decision already answered, the first time its conversation opens', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    const grounds = `**Why Friday**\n\n${'The installer is checked again. '.repeat(26)}\n\nLast line of the grounds.`;
    const asked = (await f.apply('fixture-codex', { operation: 'question', thread: alpha.task, basis: (await f.thread(alpha.task)).basis, body: 'Install on Friday?', options: ['Friday'], respondent: 'commander', affects: [], supersedes: (await f.state()).questions[0]!.id, grounds, images: [] })).key as string;
    const basis = (await f.state()).questions.find((q: { id: string }) => q.id === asked)!.response_basis;
    await f.apply('commander', { operation: 'answer', thread: alpha.task, question: asked, basis, body: 'Friday' });
    const page = await context.newPage();
    let whole = 0;
    page.on('request', r => { const h = r.headers(); if (r.url().endsWith('/api/state') && h['ac-view'] === 'board' && !h['ac-scope']) whole++; });
    await f.openAuthenticated(page, `/agent-company/ac/mission:${alpha.mission}/${alpha.task}`);
    const card = pane(page).locator(`[data-decision-target="${asked}"]`);
    await expect(card).toContainText('this question is closed');
    await expect(card.getByRole('button', { name: 'Read grounds large' })).toBeVisible();
    await card.getByRole('button', { name: 'Read grounds large' }).tap();
    await expect(card.locator('.grounds-html strong')).toHaveText('Why Friday');
    await expect(card.locator('.grounds-html').getByText('Last line of the grounds.')).toBeVisible();
    expect(whole).toBe(0);
  } finally { await context.close(); await f.close(); }
});

test('a phone opens a goal or main conversation with the reports, titles and subjects the full board shows', async ({ browser }) => {
  test.setTimeout(120000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    const main = (await f.state()).comments[0].thread as string;
    const take = await f.apply('fixture-codex', { operation: 'take', task: alpha.task, expected: (await f.thread(alpha.task)).basis.task!.expected });
    const report = (await f.apply('fixture-codex', { operation: 'report', task: alpha.task, expected: (await f.thread(alpha.task)).basis.task!.expected, sortie: take.result.key, summary: `First line. ${'Checked the installer. '.repeat(20)}End of the report.`, evidence: [{ reference: 'fixture', observation: 'Observed the caller.' }] })).result.key as string;
    const goalThread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'mission', id: alpha.mission }, body: 'How is the goal?', session: 'fixture-codex' })).result.thread as string;
    const about = (await f.apply('fixture-codex', { operation: 'question', thread: beta.task, basis: (await f.thread(beta.task)).basis, body: 'Is the other one enough?', options: ['Yes'], respondent: 'commander', affects: [], supersedes: null, about: { kind: 'thread', id: alpha.task } })).key as string;
    const read = async (page: Page) => {
      const shown: Record<string, string> = {};
      for (const thread of [goalThread, main]) {
        const state = await f.state(), board = state.boards.list.find((b: { threads: string[] }) => b.threads.includes(thread))?.key ?? 'other';
        await page.goto(`${f.origin}/agent-company/${board === 'other' ? 'other' : `ac/${board}`}/${thread}`);
        const card = pane(page).locator(`[data-reference-scope="${report}"]`);
        await expect(card, thread).toContainText('End of the report.');
        await expect(card).toContainText('Observed the caller.');
        shown[thread] = (await pane(page).locator('.reports .work-head').allInnerTexts()).join('|');
      }
      await page.goto(`${f.origin}/agent-company/ac/mission:${beta.mission}/${beta.task}`);
      const subject = pane(page).locator(`[data-decision-target="${about}"]`).getByRole('link', { name: /Conversation ·/ });
      await expect(subject).toContainText('Observe Alpha');
      shown.about = await subject.getAttribute('href') ?? '';
      return shown;
    };
    const phone = await context.newPage();
    let whole = 0;
    phone.on('request', r => { const h = r.headers(); if (r.url().endsWith('/api/state') && h['ac-view'] === 'board' && !h['ac-scope']) whole++; });
    await f.openAuthenticated(phone);
    const narrow = await read(phone);
    expect(whole).toBe(0);
    const desk = await browser.newPage();
    await f.openAuthenticated(desk);
    expect(await read(desk)).toEqual(narrow);
    await desk.close();
  } finally { await context.close(); await f.close(); }
});

test('a document opened from one board is read from the full board and stays readable after the next update', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    const page = await context.newPage();
    const scopes: (string | undefined)[] = [];
    page.on('request', r => { const h = r.headers(); if (r.url().endsWith('/api/state') && h['ac-view'] === 'board') scopes.push(h['ac-scope']); });
    await f.openAuthenticated(page, `/agent-company/ac/mission:${alpha.mission}/${alpha.task}`);
    await expect(pane(page)).toContainText('Which day for Alpha?');
    expect(scopes.every(Boolean)).toBe(true);
    await f.apply('fixture-codex', { operation: 'comment', thread: alpha.task, body: `Compare ${f.origin}/agent-company/?read=thread&id=${beta.task} first.` });
    const link = pane(page).locator(`a[href*="${beta.task}"]`);
    await expect(link).toBeVisible();
    await link.tap();
    const reader = page.locator('main.reader-stage');
    await expect(reader).toContainText('Which day for Beta?');
    expect(scopes).toContain(undefined);
    await f.apply('fixture-codex', { operation: 'comment', thread: beta.task, body: 'Another update.' });
    await expect(reader).toContainText('Another update.');
    await expect(reader).not.toContainText('not found');
  } finally { await context.close(); await f.close(); }
});

test('a message whose conversation closed while it was being saved is sent once and never returns as unsent text', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    for (const n of [1, 2, 3]) await f.apply('fixture-codex', { operation: 'comment', thread: alpha.task, body: `Earlier ${n} ${'x'.repeat(30000)}` });
    const page = await context.newPage(), address = `/agent-company/ac/mission:${alpha.mission}/${alpha.task}`;
    await f.openAuthenticated(page, address);
    await expect(pane(page)).toContainText('Which day for Alpha?');
    let release = () => {}; const gate = new Promise<void>(done => { release = done; });
    let saving = 0;
    await page.route('**/api/drafts**', async route => { if (route.request().method() === 'PUT') { saving++; await gate; } await route.continue(); });
    const editor = pane(page).getByRole('textbox', { name: 'Message', exact: true });
    await editor.fill('Send this once.');
    await pane(page).getByRole('button', { name: 'Send', exact: true }).last().tap();
    await expect.poll(() => saving).toBe(1);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).tap();
    release();
    await expect(page.getByText('1 written; not sent')).toBeVisible();
    await page.locator('main').getByRole('button', { name: /^Send/ }).last().tap();
    await expect.poll(async () => (await f.state()).comments.filter((c: { body: string }) => c.body === 'Send this once.').length).toBe(1);
    await f.apply('commander', { operation: 'comment', thread: alpha.task, body: 'Said later on the desktop.' });
    for (const n of [1, 2, 3, 4]) await f.apply('fixture-codex', { operation: 'comment', thread: alpha.task, body: `Later ${n} ${'x'.repeat(30000)}` });
    await page.goto(`${f.origin}${address}`);
    await expect(pane(page)).toContainText('Said later on the desktop.');
    await expect(editor).toHaveValue('');
    expect(await page.evaluate(() => Object.values(localStorage).filter(v => v.includes('Send this once.')).length)).toBe(0);
  } finally { await context.close(); await f.close(); }
});

const paragraphs = (name: string) => `${name} begins. ${'More of the same message. '.repeat(40)}${name} ends.`;

test('an open reader, decision or search is filled in when longer messages arrive, without another full board read', async ({ browser }) => {
  test.setTimeout(120000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    const page = await context.newPage();
    let whole = 0;
    page.on('request', r => { const h = r.headers(); if (r.url().endsWith('/api/state') && h['ac-view'] === 'board' && !h['ac-refresh']) whole++; });
    await f.openAuthenticated(page, `/agent-company/?read=thread&id=${alpha.task}`);
    const reader = page.locator('main.reader-stage');
    await expect(reader).toContainText('Which day for Alpha?');
    const before = whole;
    const link = `${f.origin}/agent-company/?read=thread&id=${beta.task}`;
    for (const name of ['One', 'Two', 'Three', 'Four', 'Five']) for (const [thread, id] of [['Alpha', alpha.task], ['Beta', beta.task]]) await f.apply('fixture-codex', { operation: 'comment', thread: id, body: paragraphs(`${thread} ${name}`) });
    await f.apply('fixture-codex', { operation: 'comment', thread: alpha.task, body: `Compare ${link} first.` });
    for (const name of ['One', 'Three', 'Five']) await expect(reader).toContainText(`Alpha ${name} ends.`);
    await reader.locator(`a[href*="${beta.task}"]`).last().tap();
    for (const name of ['One', 'Three', 'Five']) await expect(reader).toContainText(`Beta ${name} ends.`);
    expect(whole).toBe(before);
  } finally { await context.close(); await f.close(); }
});

test('search finds what arrived after it opened', async ({ browser }) => {
  test.setTimeout(120000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    const page = await context.newPage();
    await f.openAuthenticated(page);
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    const find = page.getByLabel('Find a conversation');
    await find.fill('needle ends');
    await expect(page.getByRole('region', { name: 'Matching conversations' }).locator('a')).toHaveCount(0);
    for (const task of [alpha.task, beta.task]) {
      await f.apply('fixture-codex', { operation: 'comment', thread: task, body: paragraphs('needle') });
      for (const n of [1, 2, 3]) await f.apply('fixture-codex', { operation: 'comment', thread: task, body: `Later ${n}` });
    }
    await expect(page.getByRole('region', { name: 'Matching conversations' }).locator('a')).toHaveCount(2, { timeout: 20000 });
  } finally { await context.close(); await f.close(); }
});

test('search finds the end of a long report, and an open History reads no full board for changes elsewhere', async ({ browser }) => {
  test.setTimeout(120000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    const page = await context.newPage();
    const reads: boolean[] = [];
    page.on('request', r => { const h = r.headers(); if (r.url().endsWith('/api/state') && h['ac-view'] === 'board') reads.push(!h['ac-refresh']); });
    await f.openAuthenticated(page);
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    const find = page.getByLabel('Find a conversation');
    await find.fill('needle ends');
    await expect.poll(() => reads.at(-1)).toBe(false);
    const take = await f.apply('fixture-codex', { operation: 'take', task: beta.task, expected: (await f.thread(beta.task)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: beta.task, expected: (await f.thread(beta.task)).basis.task!.expected, sortie: take.result.key, summary: paragraphs('needle'), evidence: [{ reference: 'fixture', observation: 'Observed.' }] });
    await expect(page.getByRole('region', { name: 'Matching conversations' }).locator('a')).toHaveCount(1, { timeout: 20000 });
    await find.fill('');
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('button', { name: 'History', exact: true }).tap();
    await expect(page.getByRole('region', { name: 'Decision history' })).toBeVisible();
    await expect.poll(() => reads.at(-1)).toBe(false);
    const from = reads.length;
    for (const n of [1, 2]) {
      await f.apply('fixture-codex', { operation: 'comment', thread: alpha.task, body: paragraphs(`Elsewhere ${n}`) });
      const polled = reads.length;
      await expect.poll(() => reads.length, { timeout: 20000 }).toBeGreaterThan(polled + 1);
    }
    expect(reads.slice(from)).not.toContain(true);
  } finally { await context.close(); await f.close(); }
});

test('Home after a goal drops a decision answered meanwhile and says when the rest is not yet confirmed', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    const page = await context.newPage();
    let stale = 1;
    await page.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] !== 'first' || !stale) return route.fallback();
      stale--;
      const response = await route.fetch();
      await route.fulfill({ response, headers: { ...response.headers(), 'ac-stale': '1' } });
    });
    await f.openAuthenticated(page);
    const card = (name: string) => page.locator('[data-decision]').filter({ hasText: `Which day for ${name}?` });
    await expect(card('Alpha')).toBeVisible();
    const marked = await watch(page, '.first-read .updating');
    await expect.poll(() => stale).toBe(0);
    await page.waitForTimeout(2500);
    expect(await marked(), 'a quickly confirmed answer is never marked').toBe(false);
    await menuTo(page, /Alpha works$/);
    await expect(heading(page, 'Alpha works')).toBeVisible();
    const question = (await f.state()).questions.find(q => q.thread === alpha.task)!;
    await f.apply('commander', { operation: 'answer', thread: alpha.task, question: question.id, basis: question.response_basis, body: 'Friday' });
    await wake(page);
    await expect(page.locator(`article[data-thread="${alpha.task}"]`)).toContainText('Friday');
    const first = await hold(page, headers => headers['ac-view'] === 'first');
    await views(page).getByRole('button', { name: 'Home', exact: true }).tap();
    await expect(card('Beta')).toBeVisible();
    await expect(card('Alpha')).toHaveCount(0);
    await expect(firstView(page)).toContainText('Updating…');
    first.release();
    await expect(firstView(page)).not.toContainText('Updating…');
    await expect(card('Alpha')).toHaveCount(0);
  } finally { await context.close(); await f.close(); }
});

test('a loaded board shows what changed elsewhere, says what is still loading and fills it in without waiting between conversations', async ({ page, browser }) => {
  test.setTimeout(120000);
  const f = new Fixture();
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    const codex = (command: Record<string, unknown> & { operation: string }) => f.apply('fixture-codex', command);
    const publish = async (thread: string, title: string, markdown: string) => {
      const proposal = await codex({ operation: 'propose', thread, basis: (await f.thread(thread)).basis, title, markdown, critique: { required: 0, reason: 'Routine fixture', exception: null } });
      return (await codex({ operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest })).key as string;
    };
    const handbook = await publish(alpha.task, 'Alpha handbook', 'Alpha words.');
    const others: string[] = [];
    for (let n = 0; n < 12; n++) others.push((await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Matter ${n}` })).result.thread);
    const first = (await f.state()).comments.find(c => c.thread === others[0])!;
    await f.openAuthenticated(page);
    await f.whole(page);
    await page.route('**/api/state', route => route.request().headers()['ac-refresh'] ? route.continue() : new Promise(() => {}));
    await page.evaluate(() => { new MutationObserver(() => { const said = document.querySelector('[aria-label="Decision history"], [aria-label="Recently published"]')?.textContent?.match(/\w+ \w+ unavailable|\w+ unavailable/); if (said) document.body.dataset.lost = said[0]; }).observe(document.body, { childList: true, subtree: true, characterData: true }); });
    const change = async (word: string) => { await page.context().setOffline(true); for (const thread of others) for (const n of [1, 2, 3]) await codex({ operation: 'comment', thread, body: `${n === 2 ? word : 'Note'} ${n}` }); };
    const view = (name: string) => views(page).getByRole('button', { name, exact: true }).click();

    await change('Needle');
    await page.getByLabel('Find a conversation').fill('needle');
    await page.context().setOffline(false);
    await expect(page.getByRole('region', { name: 'Matching conversations' }).locator('a')).toHaveCount(12, { timeout: 15000 });
    await page.getByLabel('Find a conversation').fill('');

    await view('Links');
    const published = page.getByRole('region', { name: 'Recently published' });
    await expect(published).toContainText('Alpha words.');
    await publish(beta.task, 'Beta handbook', 'Beta words. Read Alpha handbook first.');
    await expect(published).toContainText('Beta words.', { timeout: 15000 });

    await page.context().setOffline(true);
    for (const n of [1, 2, 3, 4]) await f.apply('commander', { operation: 'comment', thread: others[0], body: `Order ${n}` });
    await f.apply('commander', { operation: 'amend', thread: others[0], comment: first.id, body: 'Matter corrected' });
    await codex({ operation: 'question', thread: others[2], basis: (await f.thread(others[2]!)).basis, body: `Which day? ${'Long '.repeat(150)}question ends.`, options: ['Friday'], respondent: 'commander', affects: [], supersedes: null });
    const question = (await f.state()).questions.find(q => q.thread === others[2])!;
    await f.apply('commander', { operation: 'answer', thread: others[2], question: question.id, basis: question.response_basis, body: `${'Friday '.repeat(100)}it is.` });
    await page.context().setOffline(false);
    await view('Recent');
    const recent = page.getByRole('region', { name: 'Recent conversations' });
    for (const words of ['Matter corrected', 'Order 1', 'Order 4']) await expect(recent).toContainText(words, { timeout: 15000 });
    await view('Home');
    await page.getByRole('button', { name: 'History', exact: true }).first().click();
    await expect(page.getByRole('region', { name: 'Decision history' }).locator('details', { hasText: 'Which day? Long' })).toContainText(/question ends\.[\s\S]*it is\./, { timeout: 15000 });
    await expect(page.locator('body')).not.toHaveAttribute('data-lost');

    await page.unroute('**/api/state');
    await page.goto(`${f.origin}/agent-company/?wiki=${handbook}`);
    const linked = page.getByRole('region', { name: 'Linked from' });
    await expect(linked).toContainText('Beta handbook');
    await publish(others[1]!, 'Gamma handbook', 'Also read Alpha handbook.');
    await expect(linked).toContainText('Gamma handbook', { timeout: 15000 });
  } finally { await f.close(); }
});

test('a goal read alone still offers its files, the other goals it names and the way up to the company', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    await f.apply('fixture-codex', { operation: 'frame', thread: alpha.task, basis: (await f.thread(alpha.task)).basis, title: 'Alpha handoff', summary: 'Continue with the other goal.', next: 'Open it.', attention: 'none', links: [{ kind: 'task', id: beta.task }], evidence: [] });
    const page = await context.newPage();
    await f.openAuthenticated(page, `${goalPath(alpha.mission)}/${alpha.task}`);
    await pane(page).getByText('Related context · 1').tap();
    await pane(page).getByRole('button', { name: /^Open .* board/ }).tap();
    await expect(heading(page, 'Beta works')).toBeVisible();
    await page.getByRole('button', { name: 'Files', exact: true }).tap();
    const files = page.getByRole('dialog', { name: 'Project files', exact: true });
    await expect(files).toBeVisible();
    await page.goto(`${f.origin}${goalPath(beta.mission)}`);
    await expect(heading(page, 'Beta works')).toBeVisible();
    await page.getByRole('navigation', { name: 'Breadcrumb', exact: true }).getByRole('link', { name: 'Company', exact: true }).tap();
    await expect(page.getByRole('button', { name: 'Open goals and conversations', exact: true })).toBeVisible();
    await expect(page).toHaveURL(`${f.origin}/agent-company/`);
  } finally { await context.close(); await f.close(); }
});

test('a newer tap wins over Recent or Links still loading inside a goal', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    for (const [name, next] of [['Recent', 'Boards and decisions'], ['Links', 'Tokens']] as const) {
      const page = await context.newPage();
      await f.openAuthenticated(page, goalPath(alpha.mission));
      await expect(heading(page, 'Alpha works')).toBeVisible();
      const whole = await hold(page, headers => headers['ac-view'] === 'board' && !headers['ac-refresh']);
      const tab = (label: string) => page.getByRole('button', { name: label, exact: true });
      await tab(name).tap();
      await expect.poll(whole.asked).toBeGreaterThan(0);
      await tab(next).tap();
      whole.release();
      await expect(loading(page)).toHaveCount(0);
      await wake(page);
      await page.waitForTimeout(500);
      await expect(heading(page, 'Alpha works')).toHaveCount(1);
      await expect(page.locator('section.links')).toHaveCount(0);
      if (next === 'Tokens') await expect(tab(next)).toHaveAttribute('aria-expanded', 'true');
      else await tab(next).tap();
      await expect(tab('Recent')).toHaveAttribute('aria-pressed', 'false');
      await page.close();
    }
  } finally { await context.close(); await f.close(); }
});

test('Boards tapped while Forward opens a goal leaves the address at the first view', async ({ browser }) => {
  test.setTimeout(60000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser);
    const page = await context.newPage();
    await f.openAuthenticated(page);
    await menuTo(page, /Alpha works$/);
    await expect(heading(page, 'Alpha works')).toBeVisible();
    await page.goBack();
    await expect(firstView(page)).toBeVisible();
    const read = await holdScope(page, `mission:${alpha.mission}`);
    await page.goForward();
    await expect.poll(read.asked).toBeGreaterThan(0);
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    read.release();
    await expect(page).toHaveURL(`${f.origin}/agent-company/`);
    await expect(loading(page)).toHaveCount(0);
    await expect(heading(page, 'Alpha works')).toHaveCount(0);
  } finally { await context.close(); await f.close(); }
});

test('going from one goal to another reads only the one opened', async ({ browser }) => {
  test.setTimeout(60000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    const page = await context.newPage();
    await f.openAuthenticated(page, goalPath(alpha.mission));
    await expect(heading(page, 'Alpha works')).toBeVisible();
    const scopes: string[] = [];
    await menuTo(page, /^\W*Everything else$/);
    await expect(heading(page, 'Everything else')).toBeVisible();
    page.on('request', request => { if (request.url().endsWith('/api/state')) scopes.push(request.headers()['ac-scope'] ?? ''); });
    await menuTo(page, /Beta works$/);
    await expect(heading(page, 'Beta works')).toBeVisible();
    await page.waitForTimeout(500);
    const from = scopes.indexOf(`mission:${beta.mission}`);
    expect(from).toBeGreaterThanOrEqual(0);
    expect(new Set(scopes.slice(from))).toEqual(new Set([`mission:${beta.mission}`]));
  } finally { await context.close(); await f.close(); }
});

test('a goal read alone offers its files, names a conversation of another board and marks a shortened assessment', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha, beta } = await twoGoals(f, browser);
    const ask = async (thread: string, body: string, about?: string) => f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options: ['Yes'], respondent: 'commander', affects: [], supersedes: null, ...about && { about: { kind: 'thread', id: about } } });
    const budget = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Budget talk', session: 'fixture-codex' })).result.thread as string;
    await ask(budget, 'Is the budget fine?');
    const about = await ask(alpha.task, 'Does that settle it?', budget);
    const goal = (await f.apply('commander', { operation: 'discuss', target: { kind: 'mission', id: beta.mission }, body: 'How is the goal?' })).result.thread as string;
    const expected = async (task: string) => (await f.thread(task)).basis.task!.expected;
    const settle = async (task: string, summary: string) => {
      await f.apply('commander', { operation: 'grant', session: 'fixture-claude', scope: { kind: 'target', key: `task:${task}` }, capabilities: ['assess'], source: (await f.state()).comments[0].source, reason: 'Judge.' });
      const sortie = (await f.apply('fixture-codex', { operation: 'take', task, expected: await expected(task) })).result.key;
      const report = (await f.apply('fixture-codex', { operation: 'report', task, expected: await expected(task), sortie, summary, evidence: [{ reference: 'fixture', observation: 'Observed.' }] })).result.key;
      await f.apply('fixture-claude', { operation: 'assess', task, expected: await expected(task), report, verdict: 'reject', summary: `Verdict ${'long '.repeat(80)}`, evidence: [{ reference: 'fixture', observation: 'Observed.' }] });
    };
    await settle(beta.task, 'Beta done.');
    for (const n of [1, 2, 3]) {
      const task = (await f.apply('fixture-codex', { operation: 'work', thread: budget, basis: (await f.thread(budget)).basis, mission: beta.mission, mission_revision: 1, title: `Bulk ${n}`, requirements: 'Do it.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
      await settle(task, 'x'.repeat(30000));
    }
    const page = await context.newPage();
    await f.openAuthenticated(page, `${goalPath(alpha.mission)}/${alpha.task}`);
    await expect(pane(page).locator(`[data-decision-target="${about.key}"]`).getByRole('link').first()).toContainText('Budget talk');
    await page.goto(`${f.origin}${goalPath(beta.mission)}/${goal}`);
    await expect(pane(page).locator('section.reports', { hasText: 'Beta done.' }).getByRole('link', { name: 'Read the whole assessment ↗' })).toBeVisible();
    await page.goto(`${f.origin}${goalPath(beta.mission)}`);
    await page.getByRole('button', { name: 'Files', exact: true }).tap();
    await expect(page.getByRole('dialog', { name: 'Project files', exact: true })).toBeVisible();
  } finally { await context.close(); await f.close(); }
});

for (const known of [true, false]) test(`an edit names the text it replaces ${known ? 'when the server can check it' : 'only to a server that can check it'}`, async ({ page, browser }) => {
  const f = new Fixture();
  try {
    const { alpha } = await twoGoals(f, browser);
    await f.apply('commander', { operation: 'comment', thread: alpha.task, body: 'My words' });
    if (!known) {
      await page.route('**/api/state', async route => {
        const response = await route.fetch(); if (response.status() !== 200) return route.fulfill({ response });
        const board = await response.json(); delete board.comment_cursors; delete board.amendment_cursors;
        await route.fulfill({ response, json: board });
      });
    }
    await f.openAuthenticated(page, `${goalPath(alpha.mission)}/${alpha.task}`);
    await pane(page).locator('article.message', { hasText: 'My words' }).getByRole('button', { name: 'Edit', exact: true }).click();
    await pane(page).getByRole('textbox', { name: 'Edit message' }).fill('My better words');
    const [sent] = await Promise.all([page.waitForRequest(request => request.url().endsWith('/api/commands')), pane(page).getByRole('button', { name: 'Save edit' }).click()]);
    expect('expected_digest' in sent.postDataJSON().command).toBe(known);
    await expect(pane(page).locator('article.message', { hasText: 'My better words' })).toBeVisible();
    await expect(pane(page).getByRole('textbox', { name: 'Edit message' })).toHaveCount(0);
  } finally { await f.closeRouted(page); }
});

test('a goal read alone on a phone shows that its outcome is awaited, then the outcome', async ({ browser }) => {
  test.setTimeout(60000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { alpha } = await twoGoals(f, browser), task = alpha.task;
    const expected = async () => (await f.thread(task)).basis.task!.expected;
    await f.apply('commander', { operation: 'grant', session: 'fixture-claude', scope: { kind: 'target', key: `task:${task}` }, capabilities: ['assess'], source: (await f.state()).comments[0]!.source, reason: 'Judge.' });
    const sortie = (await f.apply('fixture-codex', { operation: 'take', task, expected: await expected() })).result.key;
    const report = (await f.apply('fixture-codex', { operation: 'report', task, expected: await expected(), sortie, summary: 'Done.', evidence: [{ reference: 'fixture', observation: 'Observed.' }] })).result.key;
    await f.apply('fixture-claude', { operation: 'assess', task, expected: await expected(), report, verdict: 'accept', summary: 'Good.', evidence: [{ reference: 'fixture', observation: 'Counterexample: it does not work.\nRuled out by observing that it works.' }] });
    const page = await context.newPage(), whole: string[] = [];
    page.on('request', request => { const h = request.headers(); if (request.url().endsWith('/api/state') && h['ac-view'] === 'board' && !h['ac-scope']) whole.push(request.url()); });
    await f.openAuthenticated(page, goalPath(alpha.mission));
    await expect(page.locator('[data-awaiting-outcome]')).toHaveText('Awaiting goal outcome');
    const goal = (await f.state()).goals.find(g => g.mission === alpha.mission)!;
    await f.apply('commander', { operation: 'conclude_goal', mission: alpha.mission, mission_revision: 1, work_key: goal.work_key!, outcome: 'achieved', reason: 'It works.', evidence: [{ reference: 'fixture', observation: 'Observed.' }] });
    await expect(page.locator('[data-goal-outcome]')).toHaveText('Achieved', { timeout: 15000 });
    expect(whole).toEqual([]);
  } finally { await context.close(); await f.close(); }
});

for (const [name, view] of [['a phone at 390', handset], ['a desktop at 1280', { viewport: { width: 1280, height: 800 } }]] as const) {
  test(`An open goal downloads nothing for a repeated report and shows a new message at its next read on ${name}`, async ({ browser }) => {
    test.setTimeout(90000);
    const f = new Fixture(), context = await browser.newContext(view);
    try {
      const { alpha } = await twoGoals(f, browser);
      const report = (summary: string) => f.apply('fixture-claude', { operation: 'observe', valid_seconds: 600, readings: [{ subject: 'build', level: 'attention', summary }] });
      await report('Broken');
      await f.receiverRecorded();
      const page = await context.newPage();
      const reads: { scope: string; status: number }[] = [];
      page.on('response', response => {
        const headers = response.request().headers();
        if (response.url().endsWith('/api/state') && headers['ac-view'] === 'board') reads.push({ scope: headers['ac-scope'] ?? '', status: response.status() });
      });
      await f.openAuthenticated(page, `/agent-company/ac/mission:${alpha.mission}`);
      await expect(heading(page, 'Alpha works')).toBeVisible();
      await expect.poll(() => reads.slice(-2).map(read => read.status), { timeout: 30000 }).toEqual([304, 304]);
      const settled = reads.length;
      for (let round = 1; round <= 3; round++) {
        await report('Broken');
        await expect.poll(() => reads.length, { timeout: 30000 }).toBeGreaterThanOrEqual(settled + 2 * round);
      }
      const repeated = reads.slice(settled);
      expect(repeated.map(read => read.status)).toEqual(repeated.map(() => 304));
      if (name.includes('390')) expect(new Set(repeated.map(read => read.scope))).toEqual(new Set([`mission:${alpha.mission}`]));
      await page.locator(`article[data-thread="${alpha.task}"] .note-content`).click();
      await expect(pane(page)).toBeVisible();
      await f.apply('fixture-codex', { operation: 'comment', thread: alpha.task, body: 'A new message in the open goal.' });
      const said = reads.length;
      await expect(pane(page)).toContainText('A new message in the open goal.', { timeout: 15000 });
      expect(reads.slice(said).filter(read => read.status === 200).length).toBeLessThanOrEqual(2);
    } finally { await context.close(); await f.close(); }
  });
}

const checkLine = (page: Page) => page.locator('[data-stall="conditions"]');
for (const first of ['ok', 'attention'] as const) {
  test(`Home after a goal shows a check that returned to ${first} while the goal still showed the change`, async ({ browser }) => {
    test.setTimeout(90000);
    const f = new Fixture(), context = await browser.newContext(handset);
    try {
      const { alpha } = await twoGoals(f, browser);
      const report = (level: 'ok' | 'attention') => f.apply('fixture-claude', { operation: 'observe', valid_seconds: 6000, readings: [{ subject: 'build', level, summary: 'Build' }] });
      for (const level of ['attention', 'ok', first] as const) await report(level);
      await f.receiverRecorded();
      const page = await context.newPage(), reads: string[] = [];
      let held = false;
      page.on('response', response => {
        const headers = response.request().headers();
        if (response.url().endsWith('/api/state')) reads.push(`${headers['ac-scope'] ?? headers['ac-view']} ${response.status()}`);
      });
      await page.route('**/api/state', route => held && route.request().headers()['ac-scope'] ? route.abort() : route.continue());
      await f.openAuthenticated(page, '/agent-company/');
      await expect(checkLine(page)).toHaveCount(first === 'ok' ? 0 : 1);
      await expect.poll(() => reads.slice(-2), { timeout: 30000 }).toEqual(['first 304', 'first 304']);
      await menuTo(page, /Alpha/);
      await expect(heading(page, 'Alpha works')).toBeVisible();
      const scope = `mission:${alpha.mission}`;
      await expect.poll(() => reads.at(-1), { timeout: 30000 }).toBe(`${scope} 304`);
      await report(first === 'ok' ? 'attention' : 'ok');
      await expect.poll(() => reads.lastIndexOf(`${scope} 200`) > reads.indexOf(`${scope} 304`), { timeout: 30000 }).toBe(true);
      held = true;
      await report(first);
      const left = reads.length;
      await page.goBack();
      await expect.poll(() => reads.slice(left).filter(read => read.startsWith('first')).length, { timeout: 30000 }).toBeGreaterThanOrEqual(2);
      await expect(checkLine(page)).toHaveCount(first === 'ok' ? 0 : 1);
      expect(reads.at(-1)).toBe('first 304');
    } finally { await context.close(); await f.close(); }
  });
}

test('a decision hidden by an older Home answer returns with the same answer read fresh', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    await twoGoals(f, browser);
    const page = await context.newPage(), asked: string[] = [];
    let turn = 'shown', whole = '', served = 0;
    await page.route('**/api/state', async route => {
      const headers = route.request().headers();
      if (headers['ac-view'] !== 'first') return route.continue();
      if (!whole) { const response = await route.fetch({ headers: { ...headers, 'if-none-match': '' } }); whole = await response.text(); }
      const etag = turn === 'settled' ? '"settled"' : '"shown"', known = headers['if-none-match'] ?? '';
      asked.push(`${turn} ${known}`);
      served++;
      const headed = { etag, 'ac-stale': turn === 'older' ? '1' : '0' };
      if (known === etag) return route.fulfill({ status: 304, headers: headed });
      const answer = JSON.parse(whole);
      if (turn === 'settled') { answer.decisions = []; for (const thread of answer.threads) thread.status = { ...thread.status, needs_me: false, also_needs_me: false }; }
      return route.fulfill({ json: answer, headers: headed });
    });
    const next = async (name: string) => { turn = name; const from = served; await wake(page); await expect.poll(() => served, { timeout: 15000 }).toBeGreaterThan(from); };
    await f.openAuthenticated(page, '/agent-company/');
    const card = page.locator('[data-decision]').filter({ hasText: 'Which day for Alpha?' });
    await expect(card).toBeVisible();
    await next('settled');
    await expect(card).toHaveCount(0);
    await next('older');
    await expect.poll(() => asked.filter(read => read.startsWith('older')).length, { timeout: 15000 }).toBeGreaterThan(1);
    await expect(card).toHaveCount(0);
    await next('shown');
    await expect(card).toBeVisible();
  } finally { await context.close(); await f.close(); }
});
