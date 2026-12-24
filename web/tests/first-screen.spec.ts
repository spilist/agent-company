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

test('goals show marks and counts with no tap and list work on one tap; decisions live in Decisions, not Waiting', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start();
    await company(f, page);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('main').getByRole('region', { name: 'Goals', exact: true })).toBeVisible();
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    await expect(goals).toContainText('First use works');
    await expect(goals.locator('[data-goal]').getByRole('img', { name: '0 accepted, 1 left', exact: true })).toBeVisible();
    await expect(goals.locator('[data-turn]', { hasText: 'Observe the journey' })).toBeVisible();
    await expect(goals.locator('[data-turn]', { hasText: 'Observe the journey' })).toHaveAttribute('data-state', 'ready');
    await expect(goals.locator('[data-turn]', { hasText: 'Observe the journey' })).not.toHaveAttribute('data-who');
    const ready = (await f.state()).goals.flatMap(g => g.pulse?.turns ?? []).find(t => t.title === 'Observe the journey')!.task;
    await f.apply('fixture-codex', { operation: 'hold', thread: ready, seconds: 60, reason: 'Wait for the gate' });
    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 800 });
      await page.goto(`${f.origin}/agent-company/`);
      const row = goals.locator(`[data-turn="${ready}"]`);
      await expect(row).toHaveText(/^On hold\s*Observe the journey\s*Wait for the gate · fixture-codex\s*\d+m$/);
      await expect(row).not.toHaveAttribute('data-who');
      await expect(row).toBeVisible();
      await goals.locator('button.counts').first().click();
      await expect(goals.locator('[data-check]')).toHaveAttribute('data-check', 'unobserved');
      await expect(goals.locator('[data-check]')).toHaveText('Not checked yet');
      await expect(goals.locator('[data-check]')).toBeVisible();
    }
    await f.apply('fixture-codex', { operation: 'hold', thread: ready, seconds: 0, reason: 'The gate passed' });
    await page.goto(`${f.origin}/agent-company/`);
    await expect(goals.locator(`[data-turn="${ready}"]`)).toHaveAttribute('data-state', 'ready');
    await expect(goals.locator(`[data-turn="${ready}"]`)).toHaveText(/^Ready\s*Observe the journey\s*\d+m$/);
    await expect(goals.locator(`[data-turn="${ready}"]`)).not.toHaveAttribute('data-who');
    // A question makes a decision card; Waiting must not repeat it.
    const thread = (await f.state()).threads[0].id;
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which action first?\n\n- Review the installation log\n- Check the path\n- Keep evidence\n- Contact the owner', options: ['Observe', 'Repair'], respondent: 'commander', affects: [], supersedes: null, grounds: 'Grounds for the choice.' });
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('[data-decision]')).not.toHaveCount(0);
    await expect(page.locator('main').getByRole('region', { name: 'Decisions waiting for you', exact: true })).toContainText('Which action first?');
    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 800 });
      expect(await page.locator('main.workspace').evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
      await page.locator('[data-decision] .grounds').first().click();
      const detail = page.locator('[data-decision-target]').first();
      await expect(detail.locator('.prose li')).toHaveText(['- Review the installation log', '- Check the path', '- Keep evidence', '- Contact the owner']);
      await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByLabel('Your answer', { exact: true })).toHaveCSS('background-color', await page.locator('body').evaluate(el => getComputedStyle(el).backgroundColor));
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    }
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
    const waiting = await make('Waiting repair task'), fifth = await make('Fifth repair task');
    const takeRunning = await f.apply('fixture-codex', { operation: 'take', task: running, expected: (await f.thread(running)).basis.task!.expected });
    void takeRunning;
    const takeReported = await f.apply('fixture-codex', { operation: 'take', task: reported, expected: (await f.thread(reported)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: reported, expected: (await f.thread(reported)).basis.task!.expected, sortie: takeReported.result.key, summary: 'Ready for the judge.', evidence: [{ reference: 'browser fixture', observation: 'Delivered result.' }] });
    const takeWaiting = await f.apply('fixture-codex', { operation: 'take', task: waiting, expected: (await f.thread(waiting)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'wait', task: waiting, expected: (await f.thread(waiting)).basis.task!.expected, sortie: takeWaiting.result.key, reason: 'Need a main answer.', resume_when: 'The other service needs a new reading.', uncertain: false, commit: null });
    const takeFifth = await f.apply('fixture-codex', { operation: 'take', task: fifth, expected: (await f.thread(fifth)).basis.task!.expected });
    await f.apply('commander', { operation: 'discuss', target: { kind: 'task', id: fifth }, body: 'Discuss the fifth task elsewhere.', session: 'fixture-claude' });
    expect((await f.state()).goals.flatMap(g => g.pulse?.turns.map(t => t.task) ?? [])).not.toContain(fifth);
    await page.goto(`${f.origin}/agent-company/`);
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    const waits = page.locator('main').getByRole('region', { name: 'Waiting', exact: true });
    const turn = (task: string) => goals.locator(`[data-turn="${task}"]`);
    await goals.locator('button.counts').first().click();
    await expect(turn(running)).toContainText(/^TakenRunning repair task.*main\d+m$/);
    for (const [task, who] of [[running, 'fixture-codex'], [reported, 'fixture-claude'], [waiting, 'fixture-codex'], [fifth, 'fixture-codex']] as const) { await expect(turn(task)).toHaveAttribute('data-who', who); await expect(turn(task)).toBeVisible(); }
    await expect(turn(fifth)).toContainText(/^TakenFifth repair task.*main\d+m$/);
    await expect(turn(fifth).locator('a')).toHaveAttribute('href', new RegExp(`/${fifth}$`));
    await expect(turn(reported)).toContainText(/^WaitingReported repair task.*Awaiting judgement.*Claude worker\d+m$/);
    await expect(turn(waiting)).toContainText(/^WaitingWaiting repair task.*The other service needs a new reading.*main\d+m$/);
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
    await f.apply('fixture-codex', { operation: 'wait', task: fifth, expected: (await f.thread(fifth)).basis.task!.expected, sortie: takeFifth.result.key, reason: 'Needs the reported repair.', resume_when: 'The reported repair is accepted.', uncertain: false, commit: null, after: [reported] });
    await expect(turn(fifth)).toHaveAttribute('data-state', 'waiting', { timeout: 20000 });
    // Bind the second enrolled session as main; the row follows the bound session.
    const commission = (await f.state()).commissions.find(c => c.role === 'main' && !c.revoked_at)!;
    await f.apply('fixture-claude', { operation: 'bind', commission: commission.id, generation: commission.generation, session: 'fixture-claude', reason: 'Handoff to the second session.', evidence: [{ reference: 'browser fixture', observation: 'Bound the second session.' }] });
    await page.goto(`${f.origin}/agent-company/`);
    await goals.locator('button.counts').first().click();
    // The judge of the reported task is the new main, and a former main would read "former main".
    for (const task of [reported, waiting, fifth]) { await expect(turn(task).locator('.why + span')).toHaveText('main'); await expect(turn(task)).toHaveAttribute('data-who', 'fixture-claude'); }
    expect(f.look()).toContain(`waiting ${waiting} session fixture-claude`);
    const judged = (await f.thread(reported)).basis.task!.expected, delivered = (await f.state()).journal.tasks.find(t => t.id === reported)!.latest_report!;
    await f.apply('fixture-claude', { operation: 'assess', task: reported, expected: judged, report: delivered, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'browser fixture', observation: 'Counterexample: nothing delivered.\nRuled out by reading the result.' }] });
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 800 });
      await page.goto(`${f.origin}/agent-company/`);
      await goals.locator('button.counts').first().click();
      await expect(turn(fifth)).toHaveText(/^Ready\s*Fifth repair task\s*Prerequisites accepted · any member resumes it\s*Any member\s*reported \d+m$/);
    }
    await f.apply('fixture-codex', { operation: 'comment', thread: (await f.state()).comments[0].thread, body: 'Confirm the matching release.', request_reply: true });
    await expect(page.locator('main [data-owed]', { hasText: 'Confirm the matching release.' })).toContainText('former main → main');
    for (const [width, height] of [[1280, 300], [390, 500]] as const) {
      await page.setViewportSize({ width, height });
      await page.locator('main.workspace').evaluate(el => el.scrollTo(0, 0));
      await expect(page.locator('main .waiting .head').first()).not.toBeInViewport();
      await goals.getByRole('button', { name: 'Waiting below ↓', exact: true }).click();
      await expect(page.locator('main .waiting .head').first()).toBeInViewport({ ratio: 1 });
    }
  } finally { await f.close(); }
});

test('each goal reads its latest result and its oldest turns by area on the phone first read and the full board', async ({ browser }) => {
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
    await expect(early.locator(`[data-goal="${large}"] .name p`)).toContainText(/Last accepted \d+m ago: Accepted part \d$/);
    await expect(early.locator(`[data-goal="${small}"] [data-turn="${own}"]`)).toContainText(/^Waiting.*Awaiting judgement/);
    await expect(early.locator(`[data-goal="${small}"] [data-turn="${own}"]`)).toHaveAttribute('data-who', 'commander');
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
      await expect(goals.locator('.name .place a:first-child')).toHaveText(['화이트보드', '중대']);
      await expect(goals.locator('.name p a').first()).toHaveAttribute('href', /area%3Aac%3Aboard|area:ac:board/);
      const big = goals.locator(`[data-goal="${large}"]`);
      await expect(big.locator('[data-last]')).toHaveText(/^Last accepted \d+m ago: Accepted part \d$/);
      await expect(big.locator('[data-last]')).toBeVisible();
      await expect(big.locator('[data-turn]:visible')).toHaveCount(2);
      await expect(big.locator('[data-turn]').first()).toContainText(/^WaitingReported part 1.*Awaiting judgement.*You\d+m$/);
      await expect(big.locator('[data-turn]').first()).toHaveAttribute('data-who', 'commander');
      const cells = big.getByRole('img', { name: '4 accepted, 7 left', exact: true });
      expect(await cells.evaluate(el => el.getBoundingClientRect().width <= el.closest('[data-goal]')!.clientWidth)).toBe(true);
      await big.locator('button.counts').click();
      await expect(big.locator('[data-turn]')).toHaveCount(7);
      await expect(big.locator('[data-turn]').nth(3)).toContainText(/^ReadyObserve the journey.*\d+m$/);
      await expect(big).toContainText('1 cancelled');
      expect(await big.locator('[data-count]').allInnerTexts()).toEqual(p.viewportSize()!.width < 900 ? ['0in progress', '4ready', '3waiting'] : ['0', '4', '3']);
      for (const task of [own, ...late]) expect(await p.locator(`main [data-turn="${task}"]`).count()).toBeLessThanOrEqual(1);
      await expect(big.getByRole('link', { name: 'First use works' })).toHaveAttribute('href', new RegExp(`/ac/mission(:|%3A)${large}$`));
      await big.getByRole('link', { name: 'First use works' }).click();
      const conditionsOf = p.locator('.zoom .conds li'), wide = conditionsOf.filter({ hasText: 'A long condition' });
      await expect(conditionsOf).toHaveCount(2 + 11 * 12 + 1);
      const read = await wide.locator('span').last().evaluate(el => [el.scrollWidth <= el.clientWidth, el.getBoundingClientRect().height / parseFloat(getComputedStyle(el).lineHeight)] as const);
      expect(read[0]).toBe(true);
      if (p.viewportSize()!.width < 900) expect(read[1]).toBeGreaterThan(1.5);
      await conditionsOf.last().scrollIntoViewIfNeeded();
      await expect(conditionsOf.last().locator('[data-square]')).toBeInViewport();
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
      for (const p of pages) {
        await p.goto(`${f.origin}/agent-company/`);
        const card = p.locator(`main [data-goal="${large}"]`);
        await card.locator('button.counts').click();
        const desk = p.viewportSize()!.width > 900, reports = initial.slice(1);
        const expected = pending ? [...desk ? [affected, pickup] : [], ...reports.slice(1), ...late.slice(0, desk ? 3 : 2)] : [...reports, pickup, ...desk ? late : []];
        await expect.poll(() => card.locator('[data-turn]').evaluateAll(rows => rows.map(row => row.getAttribute('data-turn')))).toEqual(expected);
        expect((await card.locator('[data-count]').allInnerTexts()).map(parseFloat)).toEqual(pending ? [0, 2, 0, 3, 2] : [0, 4, 3]);
        await expect(card.getByText(/\d+ more on the goal board/)).toHaveText(expected.length < 7 ? [`${7 - expected.length} more on the goal board`] : []);
        await expect(p.locator('main').getByText('Which part should go first?')).toHaveCount(pending ? 1 : 0);
        await expect(p.locator('[data-decision]', { hasText: 'Which part should go first?' })).toHaveCount(pending ? 1 : 0);
        if (pending && desk) for (const task of [affected, pickup]) { await expect(card.locator(`[data-turn="${task}"]`)).toContainText(/^Undecided.*Asked under Decisions.*You/); await expect(card.locator(`[data-turn="${task}"]`)).toHaveAttribute('data-who', 'commander'); }
      }
    }
    // The only report is held by someone else's question, including on the first phone read.
    const other = await f.apply('fixture-codex', { operation: 'question', thread: own, basis: (await f.thread(own)).basis, body: 'Check this result?', options: [], respondent: 'fixture-codex', affects: [{ kind: 'task', id: own }], supersedes: null });
    for (const p of pages) {
      await p.goto(`${f.origin}/agent-company/`);
      await p.locator(`main [data-goal="${small}"] button.counts`).click();
      const link = p.locator(`main [data-goal="${small}"] [data-respondent="fixture-codex"] a`);
      await expect(link).toHaveText('Waiting for main to answer');
      await expect(link).toHaveAttribute('href', new RegExp(`/${own}$`));
      if (p.viewportSize()!.width > 900) { await expect(p.locator(`main [data-turn="${own}"]`)).toContainText(/^Undecided.*Waits for an answer.*main$/); await expect(p.locator(`main [data-turn="${own}"]`)).toHaveAttribute('data-who', 'fixture-codex'); }
    }
    await f.apply('fixture-codex', { operation: 'answer', thread: own, question: other.key, basis: other.result.response_basis, body: 'Checked.' });
    for (const p of pages) {
      await p.goto(`${f.origin}/agent-company/`);
      await expect(p.locator(`main [data-goal="${small}"] [data-turn="${own}"]`)).toContainText(/^Waiting.*Awaiting judgement/);
      await expect(p.locator(`main [data-goal="${small}"] [data-turn="${own}"]`)).toHaveAttribute('data-who', 'commander');
      await p.locator(`main [data-goal="${small}"] button.counts`).click();
      await expect(p.locator(`main [data-goal="${small}"] [data-turn="${own}"] .why + span`)).toHaveText('You');
      await expect(p.locator(`main [data-goal="${small}"] [data-turn="${own}"] .why + span`)).toBeVisible();
    }
    const ask = async (on: string, where = on) => (await f.apply('fixture-codex', { operation: 'question', thread: where, basis: (await f.thread(where)).basis, body: 'Which boundary?', options: [], respondent: 'commander', affects: [{ kind: 'task', id: on }], supersedes: null }));
    const aside = (await f.apply('commander', { operation: 'discuss', target: { kind: 'task', id: late[0] }, body: 'About this part only.', session: null })).result.thread as string, wide = pages[1]!;
    const beside = await f.apply('fixture-codex', { operation: 'question', thread: aside, basis: (await f.thread(aside)).basis, body: 'Keep this part?', options: [], respondent: 'commander', affects: [], supersedes: null });
    await wide.goto(`${f.origin}/agent-company/`);
    await wide.locator(`main [data-goal="${large}"] button.counts`).click();
    await expect(wide.locator(`main [data-turn="${late[0]}"] .why`)).toHaveText('Asked under Decisions');
    await wide.locator(`main [data-turn="${late[0]}"] a`).click();
    await expect(wide.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('Keep this part?');
    await f.apply('commander', { operation: 'answer', thread: aside, question: beside.key, basis: beside.result.response_basis, body: 'Keep it.' });
    const elsewhere = await ask(late[1]!, thread);
    for (const [address, said] of [['', 'Asked under Decisions'], ['ac', 'Waits for your answer']]) {
      await wide.goto(`${f.origin}/agent-company/${address}`);
      await expect(wide.locator(`[data-decision="${elsewhere.key}"]`)).toHaveCount(address ? 0 : 1);
      await wide.locator(`main [data-goal="${large}"] button.counts`).click();
      const row = wide.locator(`main [data-turn="${late[1]}"]`);
      await expect(row.locator('.why')).toHaveText(said!);
      await expect(row.getByRole('link')).toHaveAttribute('href', new RegExp(`/${thread}$`));
    }
    await f.apply('commander', { operation: 'answer', thread, question: elsewhere.key, basis: elsewhere.result.response_basis, body: 'Go on.' });
    const onLate = await ask(late[2]!);
    const onAccepted = await ask(accepted[0]!, thread);
    await page.goto(`${f.origin}/agent-company/`);
    await f.whole(page);
    const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
    const big = goals.locator(`[data-goal="${large}"]`);
    await big.scrollIntoViewIfNeeded();
    await expect(big.locator('[data-count="undecided"]')).toHaveText('1undecided');
    await expect(big.locator('[data-count="undecided"]')).toBeInViewport({ ratio: 1 });
    for (const [asked, where] of [[onLate.key, late[2]], [onAccepted.key, thread]]) {
      const card = page.locator(`[data-decision="${asked}"]`);
      await card.scrollIntoViewIfNeeded();
      await expect(card).toContainText('Which boundary?');
      await expect(card.locator('a.grounds')).toBeInViewport({ ratio: 1 });
      await expect(card.locator('a.grounds')).toHaveAttribute('href', new RegExp(`/${where}\\?decision=${asked}$`));
    }
    await big.locator('button.counts').click();
    await expect(big.locator(`[data-turn="${late[2]}"]`)).toContainText(/^UndecidedReady part 3Asked under DecisionsYou/);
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
      await expect(pending.locator('[data-outcome]')).toHaveText('Awaiting goal outcome');
      await expect(pending.locator('[data-outcome]')).toBeVisible();
      if (p !== page) continue;
      for (const width of [320, 390]) {
        await p.setViewportSize({ width, height: 844 });
        const last = pending.locator('[data-last]');
        await expect(pending.locator('.place')).toBeVisible();
        await last.scrollIntoViewIfNeeded();
        const title = await last.locator('a').evaluate(el => {
          const text = [...el.childNodes].findLast(node => node.textContent!.includes('Readable board'))!, range = document.createRange();
          const at = text.textContent!.indexOf('Readable board');
          range.setStart(text, at); range.setEnd(text, at + 14);
          const box = range.getBoundingClientRect();
          return { x: box.right - 4, y: box.y + box.height / 2, end: el.parentElement!.getBoundingClientRect().right };
        });
        expect(title.x, `${width}`).toBeLessThan(title.end);
        await p.touchscreen.tap(title.x, title.y);
        await expect(p).toHaveURL(new RegExp(`${own}$`));
        await p.goto(`${f.origin}/agent-company/`);
        await f.whole(p);
      }
    }
    const smallGoal = (await f.state()).goals.find(g => g.mission === small)!;
    await f.apply('commander', { operation: 'conclude_goal', mission: small, mission_revision: 1, work_key: smallGoal.work_key!, outcome: 'achieved', reason: 'The board is readable again.', evidence: [{ reference: 'browser fixture', observation: 'Checked the accepted result.' }] });
    expect((await f.state()).goals.find(g => g.mission === small)!.closed).toBe(true);
    expect((await f.state()).goals.find(g => g.mission === small)!.awaiting_outcome).toBeUndefined();
    for (const p of pages) {
      await p.goto(`${f.origin}/agent-company/`);
      await f.whole(p);
      const closedGoal = p.locator('main').getByRole('region', { name: 'Goals', exact: true }).locator(`[data-goal="${small}"]`);
      await expect(closedGoal.locator('[data-outcome]')).toHaveText('Achieved, a question is open');
      await expect(closedGoal.locator('[data-outcome]')).toBeVisible();
    }
    await page.goto(`${f.origin}/agent-company/`);
    await f.whole(page);
    await expect(goals.locator('.top .dim')).toHaveText('1 open, 1 closed');
    const done = goals.locator(`[data-goal="${small}"]`);
    await expect(big.locator('[data-outcome]')).toHaveCount(0);
    await expect(done.locator('[data-outcome]')).toHaveText('Achieved, a question is open');
    await expect(done.locator('.name p')).toContainText(/Last accepted \d+m ago: Readable board on a phone$/);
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
    await expect(big.locator('.name p')).toContainText(/Last accepted \d+m ago/);
    await expect(done).toHaveCount(0);
    await expect(goals.locator('.top .dim')).toHaveText('1');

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
      const result = p.locator(`main [data-goal="${large}"] [data-last] a`);
      await expect(p.locator(`main [data-goal="${large}"] [data-last] time`)).toHaveAttribute('datetime', previous.at);
      await expect(result).toHaveText(/^Accepted \d+m ago: Accepted part 3$/);
      await expect(p.locator(`main [data-goal="${large}"] [data-last]`)).toHaveText(/^Accepted \d+m ago: Accepted part 3$/);
      await expect(result.locator('time')).toHaveAttribute('datetime', previous.at);
      await expect(result).toHaveAttribute('href', new RegExp(`/${accepted[2]}$`));
    }
  } finally { await phone.close(); await desk.close(); await f.close(); }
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
    await expect(goals.locator(`[data-goal="${goal}"] [data-turn]`)).toContainText(/^Waiting/);
    await expect(goals.locator(`[data-goal="${goal}"]`)).toContainText('Nothing accepted yet');
    const counts = (mission: string) => goals.locator(`[data-goal="${mission}"] [data-count]:visible`);
    await expect(counts(goal)).toHaveText(['0in progress', '0ready', '1waiting']);
    await expect(counts(quiet)).toHaveText(['0in progress', '1ready', '0waiting']);
    await expect(goals.locator(`[data-goal="${goal}"] button.counts`)).toHaveAttribute('aria-expanded', 'false');
    await goals.locator(`[data-goal="${goal}"] button.counts`).click();
    const row = goals.locator(`[data-turn="${judged}"]`);
    await expect(row).toBeInViewport();
    await expect(row).toContainText(long);
    await expect(row).toContainText('Waiting for a designated reviewer with current assessment authority');
    await expect(row).toContainText('former main');
    await expect(row).toHaveAttribute('data-former', 'true');
    await expect(row.locator('.since')).toHaveText(/^\d+m$/);
    await expect(row.locator('.since')).toBeVisible();
    await expect(goals.locator(`[data-goal="${quiet}"] [data-turn="${fresh}"]`)).toHaveText(/^Ready\s*Nobody has taken this\s*\d+m$/);
    await expectState(views, 'first');
    // The long title wraps inside the phone width.
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    const phoneText = (await row.innerText()).replace(/\d+m/g, 'N').split(/\s+/);

    // Desktop, full board: the same row, drawn once on the screen, and not again under Waiting.
    const wide = await desk.newPage();
    await f.connect(wide);
    await wide.locator(`main [data-goal="${goal}"] button.counts`).click();
    const deskRow = wide.locator(`main [data-turn="${judged}"]`);
    await expect(deskRow).toHaveCount(1);
    expect((await deskRow.innerText()).replace(/\d+m/g, 'N').split(/\s+/)).toEqual(phoneText);
    await expect(wide.locator('main a').filter({ hasText: long })).toHaveCount(1);
    // Opening the row reaches the original conversation of the work.
    await deskRow.getByRole('link').click();
    await expect(wide.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('Ready for the judge.');
    for (const side of ['open', 'collapsed']) {
      await wide.evaluate(side => localStorage.setItem('ac.side', side), side);
      await wide.goto(`${f.origin}/agent-company/`);
      await deskRow.getByRole('link').click();
      await expect(wide.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('Ready for the judge.');
      for (const width of [1024, 1280, 1440]) {
        await wide.setViewportSize({ width, height: 800 });
        await expect(deskRow).toBeVisible();
        const fit = await wide.locator('main.workspace').evaluate(el => {
          const least = (what: string) => Math.min(...[...el.querySelectorAll(what)].map(n => n.getBoundingClientRect().width));
          return { over: el.scrollWidth - el.clientWidth, name: least('.goals [data-goal] .name'), title: least('.goals [data-turn] > a'), said: least('.board-row > summary > span, section.board-row > span') };
        });
        expect(fit.over, `${width} ${side}`).toBe(0);
        expect(Math.min(fit.name, fit.title, fit.said), `${width} ${side} ${JSON.stringify(fit)}`).toBeGreaterThan(200);
      }
    }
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

test('phone home shows decisions, promises, blocked work and goals by default and folds internal details', async ({ browser }, info) => {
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
    const promises = main.locator('[aria-label="Promises"]');
    await expect(promises.locator('summary')).toContainText('2 open, 1 overdue');
    await expect(promises.locator('[data-overdue="true"]')).toContainText('Overdue');
    await expect(promises.locator('[data-promise]')).toHaveCount(2);
    await expect(promises.locator('[data-promise]').filter({ hasText: 'Refresh the meeting notes' })).toHaveAttribute('data-overdue', 'false');
    const goals = main.getByRole('region', { name: 'Goals', exact: true });
    await expect(goals.locator(`[data-turn="${waiting}"]`)).toContainText(/^Waiting.*The other service needs a new reading\./);
    await expect(goals.locator('[data-state="waiting"]:visible')).toHaveCount(3);
    await expect(goals.locator('[data-state="waiting"]:visible', { hasText: 'Awaiting judgement' })).toHaveCount(1);
    for (const fold of await goals.locator('button.counts').all()) await expect(fold).toHaveAttribute('aria-expanded', 'false');
    await expect(goals).not.toContainText('Need a reading.');
    await expect(goals.locator('[data-turn]').filter({ hasText: 'On hold' })).toContainText('Wait for the gate');
    await expect(main.locator('[data-decision]')).toBeInViewport();
    expect((await main.locator('[data-decision]').last().boundingBox())!.y).toBeLessThan((await main.locator('[data-work-summary]').boundingBox())!.y);
    const requests = main.locator('[data-requests]');
    await expect(requests).toBeVisible();
    await f.apply('fixture-codex', { operation: 'comment', thread: notes, body: 'It follows the merge.', in_reply_to: (await f.state()).comments.find(c => c.thread === notes && c.actor === 'commander')!.id, reason: 'The promise covers it.' });
    await expect(requests).toHaveCount(0);
    await f.apply('commander', { operation: 'comment', thread: notes, body: 'Also the March notes.' });
    await requests.locator('summary').click();
    await expect(requests.locator('a', { hasText: 'Refresh the meeting notes' })).toBeVisible();
    await requests.locator('summary').click();
    await expect(goals.locator('[data-turn]').filter({ hasText: 'On hold' })).toBeVisible();
    // Every home row links to its own conversation, including one that no decision, question or
    // machine selection would otherwise bring into the first read.
    const notePromise = home.promises.find(p => p.body.startsWith('Refresh the meeting notes'))!;
    expect(notePromise.thread).toBe(notes);
    for (const row of home.blocked) {
      expect(row.thread).toBeTruthy();
      expect(await goals.locator(`[data-turn="${row.task}"] a`).getAttribute('href')).toContain(row.thread!);
    }
    await promises.locator('summary').click();
    for (const promise of [notePromise, home.promises.find(p => p.overdue)!]) {
      const link = promises.locator(`[data-promise="${promise.id}"] a`);
      await expect(link).toBeVisible();
      await expect(link).toHaveAttribute('href', new RegExp(`/${promise.thread}$`));
      await link.click();
      await expect(page).toHaveURL(new RegExp(promise.thread));
      await page.goBack();
    }
    await expect(main.locator('[data-goal]')).toHaveCount(5);
    await expect(main.locator('[data-goal] .name p', { hasText: /Last accepted \d+m ago/ })).toHaveCount(1);
    const snapshot = await main.evaluate(el => {
      const nodes = [...el.querySelectorAll('p, h2, h3, li, article, button, a, time, summary, label, input, textarea, details')].filter(node => {
        const r = node.getBoundingClientRect(); const s = getComputedStyle(node);
        return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && r.top < innerHeight;
      });
      return { visibleNodes: nodes.length, lines: (el as HTMLElement).innerText.split('\n').map(line => line.trim()).filter(Boolean) };
    });
    writeFileSync(info.outputPath('home-default-390.json'), JSON.stringify(snapshot, null, 2));
    await page.screenshot({ path: info.outputPath('home-default-390.png') });
    await expect(main.getByText('Accepted work may not be in it yet')).toHaveCount(0);
    const text = await main.innerText();
    expect(text).not.toContain('A withdrawn promise that Home must not show.');
    expect(home.promises).toHaveLength(2);
    expect((await f.state()).promises!.filter(p => p.status === 'withdrawn')).toHaveLength(1);
    expect(home.blocked).toHaveLength(2);
    expect(home.goals).toHaveLength(5);
    const look = f.look();
    expect(look).toContain('promises open 2 overdue 1');
    expect(look).toContain('blocked 2');
    expect(look).toContain('blocked on_hold');
    expect(look).toContain('The other service needs a new reading.');
    expect(look).not.toContain('Need a reading.');
    expect(look).not.toContain('Accepted does not mean installed');
    await page.getByRole('button', { name: 'Open goals and conversations', exact: true }).click();
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await page.locator('button[title="Settings"]').click();
    await page.getByText('About this page', { exact: true }).click();
    await expect(page.locator('[data-installed]')).toBeVisible();
    await expect(page.locator('[data-installed]')).toContainText(/^aaaaaaaa, start not confirmed\. Accepted work may not be in it yet\.$/);
    await page.keyboard.press('Escape');
    await expect(page.locator('main .name .place a:first-child')).toHaveText(['대화', '화이트보드', '화이트보드', '중대', '중대']);
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await expect(page.locator('.side')).toContainText('화이트보드');
    const reported = tasks[1]!;
    const asked = await f.apply('fixture-codex', { operation: 'question', thread: reported, basis: (await f.thread(reported)).basis, body: 'Install or hold this report?', options: ['Install 0123456789abcdef0123456789abcdef01234567', 'Hold'], respondent: 'commander', affects: [], supersedes: null });
    await f.apply('commander', { operation: 'answer', thread: reported, question: asked.key, basis: asked.result.response_basis, body: 'Hold' });
    await page.reload();
    await expect(page.locator('main.workspace')).toBeVisible();
    const mission = (await f.state()).goals.find(g => g.work.some(w => w.task === reported))!.mission;
    const card = page.locator(`main [data-goal="${mission}"]`);
    await card.locator('button.counts').click();
    await expect(card.locator(`[data-turn="${reported}"][data-state="waiting"]`)).toContainText(/^On hold.*commander answered: Hold.*You\d+m$/);
    await expect(card.locator(`[data-turn="${reported}"]`)).not.toContainText(/worker/i);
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
    home: { promises: [], goals: [], blocked: [], stalled: { main_missing: true, wip_full: true, wip_open: 5, wip_limit: 5, conditions_attention: 2, conditions_unknown: 1, conditions_board: 'area:ac:company', attention: [`red main · merges frozen ${'and one check says much more than two phone lines hold '.repeat(4)}`, `mutation report · ${'one check says much more than a phone line can hold '.repeat(4)}`] }, installed: { rev: 'a'.repeat(40), confirmed: true } },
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
  await expect(main.locator('[data-stall="main"]')).toContainText('No company lead is connected Your message stays on the board until an owner connects.');
  await expect(main.locator('[data-stall="wip"]')).toContainText('Goal limit reached · 5 open, limit 5');
  await expect(main.locator('[data-stall="conditions"]')).toContainText('Standing checks · 2 need attention, 1 unknown');
  const checks = main.locator('[data-stall="conditions"]');
  await expect(checks.locator('summary')).toContainText('red main · merges frozen');
  const brief = await checks.locator('.brief').evaluate(el => [el.clientHeight / parseFloat(getComputedStyle(el).lineHeight), el.scrollHeight > el.clientHeight] as const);
  expect(Math.round(brief[0])).toBe(2);
  expect(brief[1]).toBe(true);
  await checks.locator('summary').click();
  await expect(checks.locator('p').first()).toHaveText(/^red main · merges frozen .*two phone lines hold $/);
  await expect(checks.getByText(/^mutation report/)).toBeVisible();
  await expect(main.locator('[data-stall="conditions"] a')).toHaveAttribute('href', /area%3Aac%3Acompany|area:ac:company/);
  await page.screenshot({ path: info.outputPath('home-stalled-390.png') });
});

type ScopedRead = { view: string; scope: string; refresh: string; known: boolean; status: number };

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
    page.on('request', request => { if (request.url().endsWith('/api/state')) { const h = request.headers(); reads.push({ view: h['ac-view'] ?? 'full', scope: h['ac-scope'] ?? '', refresh: h['ac-refresh'] ?? '', known: !!h['if-none-match'], status: 0 }); } });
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
    expect(reads.slice(before).filter(r => r.view === 'board' && !r.scope && !r.known).length, JSON.stringify(reads.slice(before))).toBe(1);
    expect(reads.filter(r => r.view === 'board').every(r => (!r.scope || r.scope === key) && r.refresh === '1')).toBe(true);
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
    const over = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'Finish the handover', intent: 'Nothing is left to do.', source, reason: 'Handover check.' })).result.object as string;
    await f.stop();
    const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    try {
      const now = Math.floor(Date.now() / 1000);
      const at = new Date(now * 1000).toISOString();
      db.exec("DELETE FROM workspace_schedule_runs WHERE device='goal-premortem'; DELETE FROM workspace_schedules WHERE device='goal-premortem'");
      db.prepare("INSERT INTO workspace_schedules VALUES ('goal-premortem',10800,?,?,?,?)").run(now + 10800, now, now, 'Sampled goals');
      const sample = {
        at,
        goals: { [mission]: { open: {} }, [over]: { open: { finished: {} } } },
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
      await expect(card.locator('[data-check] summary')).toHaveText(/^Last checked .* ago · 1 task new or changed since$/);
      await expect(card.locator('[data-check] summary')).toBeVisible();
      await expect(goals.locator(`[data-goal="${over}"] [data-check]`)).toHaveCount(0);
      await card.locator('button.counts').click();
      await expect(card.locator('[data-check]')).toHaveAttribute('data-check', 'changed');
      await goals.locator(`[data-goal="${over}"] button.counts`).click();
      await expect(goals.locator(`[data-goal="${over}"] [data-check="changed"]`)).toHaveText(/^1 task not looked at · Last checked .* ago · all the unfinished work it saw has closed since$/);
      await expect(goals.locator(`[data-goal="${over}"] [data-check]`)).toBeVisible();
      await expect(card.locator('[data-check] summary')).toHaveText(/^1 task paused on a recorded wait · Last checked .* ago · 1 task new or changed since$/);
      await expect(card.locator(`[data-turn="${task}"]`)).toHaveAttribute('data-state', 'ready');
      await expect(card.locator(`[data-turn="${task}"]`)).not.toContainText('finance');
      await card.locator('[data-check] summary').click();
      const item = card.locator(`[data-check-item="${task}"]`);
      await expect(item).toContainText('paused · held by main: Awaiting finance approval');
      await expect(item.locator('[data-check-changed]')).toBeVisible();
      await expect(item).toContainText('changed since this check · advice then: Respect the recorded wait and check its release');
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
      await expect(card.locator('[data-check]')).toHaveText('The last check failed or did not finish');
      await expect(card.locator('[data-check]')).toBeVisible();
      await card.locator('button.counts').click();
      await expect(card.locator('[data-check]')).toHaveAttribute('data-check', 'uncertain');
      await expect(card.locator('[data-check-item]')).toHaveCount(0);
      await expect(card).not.toContainText(/advice then|Last checked/);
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
        await expect(card(running).locator('[data-check] summary')).toHaveText(/^1 task had not moved for 3 hours, 1 of 1 without a comment · Last checked \d+m ago$/);
        await expect(card(running).locator('[data-check] summary')).toBeVisible();
        await expect(card(fresh).locator('[data-check]')).toHaveCount(0);
        for (const mission of [fresh, running, busy]) await card(mission).locator('button.counts').click();
        await expect(card(fresh).locator('[data-check="unobserved"]')).toHaveText('Not checked yet');
        await expect(card(running)).toContainText('1 task had not moved for 3 hours');
        await expect(card(busy)).toContainText('6 tasks paused on a recorded wait');
        await expect(card(running).locator('[data-turn]')).toContainText(/^TakenCarry the parcel.*main4h \d+m$/);
        await expect(card(busy)).not.toContainText('had not moved');
        await expect(card(busy).locator('[data-turn][data-state="waiting"]')).toHaveCount(6);
        const row = card(busy).locator('[data-turn]').last();
        const number = (await row.innerText()).match(/Parcel (\d+)/)![1];
        await expect(row).toContainText('Waiting for approval ' + number);
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
        if (phone) await expectState(reads, 'first');
        await card(busy).locator('[data-check] summary').click();
        await expect(card(busy).locator('[data-check-item]')).toHaveCount(6);
        await expect(card(busy).locator('[data-check-changed]')).toHaveCount(0);
        const item = card(busy).locator('[data-check-item]', { hasText: `Parcel ${number}` });
        await expect(item).toContainText(`held by main: Waiting for approval ${number}`);
        await expect(item).toContainText('next: Respect the recorded wait and check its release');
        await item.getByRole('link', { name: 'evidence' }).click();
        await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('Parcel ' + number);
      } finally { await page.close(); }
    }
    await f.stop();
    const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    try {
      db.exec("UPDATE workspace_schedule_runs SET result=json_set(result,'$.at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-4 hours')) WHERE device='goal-premortem'");
      db.prepare("UPDATE workspace_schedules SET next_due_at=? WHERE device='goal-premortem'").run(Math.floor(Date.now() / 1000) + 86400);
    } finally { db.close(); }
    await f.restart();
    const page = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
    try {
      await f.openAuthenticated(page);
      for (const mission of [busy, fresh, running]) {
        const said = page.locator('main [data-goal="' + mission + '"] [data-check]');
        await expect(said).toHaveAttribute('data-check', 'stale');
        await expect(said).toContainText(mission === fresh ? /^The next check is late · Not checked yet$/ : /^\s*The next check is late.*Last checked 4h \d+m ago/);
        await expect(said).toBeVisible();
      }
    } finally { await page.close(); }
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
    home: { promises: [], goals: [], blocked: [], stalled: { main_missing: false, main_receiver: { session: 'main', receiver: 'approximate', label: 'Waiting: overlord is not certain which session the pane runs', detail: 'shared codex window', action: 'Reopen this session exactly with the relieve skill (same thread, no shared writer, configured title), or read pending messages with ac workspace show and acknowledge each with ac workspace apply', pending: 50, observed_at: at }, wip_full: false, wip_open: 0, wip_limit: 5, conditions_attention: 0, conditions_unknown: 0, conditions_board: null }, installed: null },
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
      await expect(notice).toContainText('Waiting: overlord is not certain which session the pane runs shared codex window');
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
      if (name === 'Settings') await page.getByRole('button', { name: 'Open goals and conversations', exact: true }).tap();
      await tab(name).tap();
      if (name === 'Recent') await expect(page.getByRole('region', { name: 'Recent conversations' })).toBeVisible(); else await expect.poll(read.asked).toBeGreaterThan(0);
      if (name === 'Settings') await page.getByRole('dialog', { name: 'Settings', exact: true }).getByRole('button', { name: 'Close', exact: true }).tap();
      const boards = page.getByRole('button', { name: 'Boards and decisions', exact: true });
      await boards.tap();
      if (await boards.getAttribute('aria-pressed') !== 'true') await boards.tap();
      read.release();
      if (name !== 'Recent') await expect(page.locator('[data-notice="workspace-first-read"]')).toHaveCount(0);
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
    await page.getByRole('form', { name: 'New post-it composer', exact: true }).getByRole('button', { name: 'Send', exact: true }).tap();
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
    const others: string[] = [];
    for (let n = 0; n < 12; n++) others.push((await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Matter ${n}` })).result.thread);
    await publish(others[5]!, 'Older guide', 'Folded words.'); const handbook = await publish(alpha.task, 'Alpha handbook', 'Alpha words.');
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

    const asked = new Set<string>(); page.on('request', r => { asked.add(r.headers()['ac-thread'] ?? ''); });
    await view('Links');
    const published = page.getByRole('region', { name: 'Recently published' });
    await expect(published).toContainText('Alpha words.'); expect([...asked].filter(Boolean), 'a folded page is not read').toEqual([alpha.task]);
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
    await view('Home'); await page.getByRole('button', { name: 'History', exact: true }).first().click();
    const settled = page.getByRole('region', { name: 'Decision history' }).locator('details', { hasText: 'Which day? Long' });
    await settled.locator('summary').first().click();
    await expect(settled).toContainText(/question ends\.[\s\S]*it is\./, { timeout: 15000 });
    await expect(page.locator('body')).not.toHaveAttribute('data-lost');
    await page.unroute('**/api/state'); await page.goto(`${f.origin}/agent-company/?wiki=${handbook}`);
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
    for (const [name, next] of [['Recent', 'Boards and decisions'], ['Links', 'Capacity']] as const) {
      const page = await context.newPage();
      await f.openAuthenticated(page, goalPath(alpha.mission));
      await expect(heading(page, 'Alpha works')).toBeVisible();
      const whole = await hold(page, headers => headers['ac-view'] === 'board' && !headers['ac-scope']);
      const tab = (label: string) => page.getByRole('button', { name: label, exact: true });
      await tab(name).tap();
      if (name === 'Links') await expect.poll(whole.asked).toBeGreaterThan(0);
      await tab(next).tap();
      whole.release();
      await expect(loading(page)).toHaveCount(0);
      await wake(page);
      await page.waitForTimeout(500);
      await expect(heading(page, 'Alpha works')).toHaveCount(1);
      await expect(page.locator('section.links')).toHaveCount(0);
      if (next === 'Capacity') await expect(tab(next)).toHaveAttribute('aria-expanded', 'true');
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
        const response = await route.fetch({ headers: { ...route.request().headers(), 'ac-base': '' } }); if (response.status() !== 200) return route.fulfill({ response });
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
      const reads: { scope: string; status: number; thread?: string }[] = [];
      page.on('response', response => {
        const headers = response.request().headers();
        if (response.url().endsWith('/api/state') && headers['ac-view'] === 'board') reads.push({ scope: headers['ac-scope'] ?? '', status: response.status(), thread: headers['ac-thread'] });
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
      await expect(page.getByText('Workspace unavailable')).toHaveCount(0);
      if (name.includes('390')) expect(new Set(repeated.map(read => read.scope))).toEqual(new Set([`mission:${alpha.mission}`]));
      await page.locator(`article[data-thread="${alpha.task}"] .note-content`).click();
      await expect.poll(() => reads.slice(-2).map(read => [read.thread, read.status]), { timeout: 30000 }).toEqual([[alpha.task, 304], [alpha.task, 304]]);
      await expect(pane(page)).toContainText('Which day for Alpha?');
      await expect(page.getByText('Workspace unavailable')).toHaveCount(0);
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
      const { alpha, beta } = await twoGoals(f, browser), about = (await f.thread(beta.task)).basis;
      const gated = (await f.apply('fixture-codex', { operation: 'work', thread: beta.task, basis: about, mission: beta.mission, mission_revision: 1, title: 'Gate Beta', requirements: 'Wait.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
      await f.apply('fixture-codex', { operation: 'hold', thread: gated, seconds: 600, reason: 'Wait for the gate' });
      const report = (level: 'ok' | 'attention') => f.apply('fixture-claude', { operation: 'observe', valid_seconds: 6000, readings: [{ subject: 'build', level, summary: 'Build' }] });
      for (const level of ['attention', 'ok', first] as const) await report(level);
      await f.receiverRecorded();
      const page = await context.newPage(), reads: string[] = [];
      let held = false, cut = false;
      page.on('response', response => {
        const headers = response.request().headers();
        if (response.url().endsWith('/api/state')) reads.push(`${headers['ac-scope'] ?? headers['ac-view']} ${response.status()}`);
      });
      await page.route('**/api/state', route => (route.request().headers()['ac-scope'] ? held : cut) ? route.abort() : route.continue());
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
      cut = true;
      await page.goBack();
      const other = page.locator(`main [data-goal="${beta.mission}"]`);
      await expect(other.locator(`[data-turn="${gated}"]`)).toContainText(/^On holdGate Beta.*Wait for the gate/);
      expect((await other.locator('[data-count]').allInnerTexts()).map(parseFloat)).toEqual([0, 1, 0, 0, 1]);
      await expect(other.getByRole('img', { name: '0 accepted, 2 left', exact: true })).toBeVisible();
      const left = reads.length;
      cut = false;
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
      if (!whole) { const response = await route.fetch({ headers: { ...headers, 'if-none-match': '', 'ac-base': '' } }); whole = await response.text(); }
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
