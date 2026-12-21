import { test, expect, type Locator } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

function changedRuleRepository() {
  const repo = mkdtempSync(join(tmpdir(), 'ac-rule-browser-'));
  const git = (args: string[]) => execFileSync('git', args, { cwd: repo, encoding: 'utf8' }).trim();
  execFileSync('git', ['clone', '--shared', '--quiet', resolve('..'), repo]);
  const seat = join(repo, 'crates/ac-cli/src/journal/spec/Workspace/Seat.lean');
  const before = readFileSync(seat, 'utf8');
  const after = before
    .replace('live && (named || !reporter)', 'live && (named || reporter)')
    .replace('judges false true true true = false', 'judges false true true true = true')
    .replace('judges false true true false = true', 'judges false true true false = false');
  if (after === before) throw new Error('The shared judge-seat rule fixture no longer matches this checkout');
  writeFileSync(seat, after);
  execFileSync('lake', ['-d', 'crates/ac-cli/src/journal/spec', 'exe', 'journalspec', 'generate'], { cwd: repo });
  const caller = join(repo, 'crates/ac-cli/src/workspace/lifecycle.rs');
  const callerBefore = readFileSync(caller, 'utf8');
  const callerAfter = callerBefore.replace('reporter == Some(actor),\n        )\n    }\n}', 'reporter == Some(actor),\n        ) && true\n    }\n}');
  if (callerAfter === callerBefore) throw new Error('The shared judge-seat caller fixture no longer matches this checkout');
  writeFileSync(caller, callerAfter);
  git(['add', 'crates/ac-cli/src/journal/spec/Workspace/Seat.lean', 'crates/ac-cli/src/workspace/generated.rs', 'crates/ac-cli/src/workspace/lifecycle.rs']);
  git(['-c', 'user.name=Rule check', '-c', 'user.email=rule-check', 'commit', '--quiet', '-m', 'Change the judge seat']);
  return { repo, head: git(['rev-parse', 'HEAD']), cleanup: () => rmSync(repo, { recursive: true, force: true }) };
}

test('a decision reads its grounds large, takes a choice with an opinion or an opinion alone', async ({ browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await phone.newPage();
  try {
    await f.start();
    await f.connect(page);
    const first = await f.say(page, 'Move the project to a new workspace?');
    await f.enroll(); await f.frame(first);
    const source = (await f.state()).comments[0].source;
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: (await f.thread(first)).basis, mission: null, mission_revision: null, title: 'Workspace move', intent: 'Keep the board available after the move.', source, reason: 'Interpret the original request' });
    const thread = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: (await f.thread(first)).basis, mission: goal.result.object, mission_revision: 1, title: 'Move the project', requirements: 'The commander judges the move.', consumer: 'commander', session: 'fixture-codex' })).result.object as string;
    const grounds = '**Workspace** move.\n\n| Step | Who |\n|---|---|\n| approve | commander |\n\n<script>alert(1)</script>';
    const asked = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Move to the new workspace now?', options: ['Move now', 'Move later'], respondent: 'commander', affects: [], supersedes: null, grounds, images: [] });
    const question = (asked as { key: string }).key;

    // Open the decision by its own address and read the grounds large.
    const address = `/agent-company/ac/mission:${goal.result.object}/${thread}`;
    await page.goto(`${f.origin}${address}?decision=${question}`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await expect(pane.getByRole('article', { name: 'Message from fixture-codex' }).getByText('Move to the new workspace now?', { exact: true })).toBeVisible();
    const card = pane.locator(`[data-decision-target="${question}"]`);
    await expect(card.locator('.grounds-html').getByText('Workspace', { exact: true })).toBeVisible();
    await expect(card.locator('.grounds-html table')).toBeVisible();
    await expect(card.getByRole('button', { name: /redo/i })).toHaveCount(0);
    expect(await card.locator('.grounds-html').evaluate(el => el.innerHTML)).not.toContain('<script');
    await page.screenshot({ path: info.outputPath('decision-grounds-390x844.png') });

    // A choice and an opinion travel together.
    await card.getByLabel('Your answer', { exact: true }).fill('After the backup is ready.');
    await card.getByRole('button', { name: 'Move now', exact: true }).tap();
    await expect(card.getByText('Response recorded')).toBeVisible();
    const answered = await f.state();
    const answerId = answered.questions.find(q => q.id === question)!.answer!;
    expect([answered.comments.find(c => c.id === answerId)!.body]).toEqual(['Move now\n\nAfter the backup is ready.']);

    // An opinion sent alone stays in the conversation and the question stays open.
    const second = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Keep the old backup?', options: ['Keep it'], respondent: 'commander', affects: [], supersedes: null });
    const secondId = (second as { key: string }).key;
    await page.goto(`${f.origin}${address}?decision=${secondId}`);
    const opinion = pane.locator(`[data-decision-target="${secondId}"]`);
    await expect(pane.getByRole('article', { name: 'Message from fixture-codex' }).getByText('Keep the old backup?', { exact: true })).toBeVisible();
    const field = opinion.getByLabel('Your answer', { exact: true });
    const post = opinion.getByRole('button', { name: 'Note only', exact: true });
    const hide = pane.getByRole('button', { name: 'Hide keyboard', exact: true });
    await field.tap();
    await field.fill('Yes, keep it for a week.');
    const actions = opinion.locator('.actions button');
    await expect(actions).toHaveCount(4);
    expect(await actions.evaluateAll(nodes => new Set(nodes.map(el => Math.round(el.getBoundingClientRect().top))).size)).toBe(1);
    await expect(hide).toHaveCount(1);
    await post.tap();
    await expect(hide).toHaveCount(0);
    await expect(field).toHaveValue('');
    const kept = await f.state();
    const keptQuestion = kept.questions.find(q => q.id === secondId)!;
    expect(keptQuestion.answer).toBeNull();
    expect(keptQuestion.state).toBe('yours');
    expect((kept.decisions ?? []).some(d => d.question === secondId)).toBe(true);
    expect(kept.comments.some(c => c.thread === thread && c.body === 'Yes, keep it for a week.')).toBe(true);

    // A delayed receipt must not clear the next opinion or detach its keyboard.
    const gate = Promise.withResolvers<void>();
    const arrived = Promise.withResolvers<void>();
    await page.route('**/api/commands', async route => {
      const response = await route.fetch();
      arrived.resolve();
      await gate.promise;
      await route.fulfill({ response });
    }, { times: 1 });
    try {
      await field.tap();
      await field.fill('A second note.');
      await post.tap();
      await arrived.promise;
      await field.fill('Keep this new draft.');
    } finally { gate.resolve(); }
    await expect(post).toBeEnabled();
    await expect(field).toHaveValue('Keep this new draft.');
    await expect(hide).toHaveCount(1);
    await hide.tap();
    await page.reload();
    await expect(field).toHaveValue('Keep this new draft.');
  } finally { await phone.close(); await f.close(); }
});

// An evidence page shows inside the decision, sealed from the workspace,
// and its address opens at the first line even after new messages arrive.
test('an evidence page shows inside the decision, sealed, and its address opens at the first line', async ({ browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await phone.newPage();
  try {
    await f.start();
    await f.connect(page);
    const first = await f.say(page, 'Show the evidence page?');
    await f.enroll(); await f.frame(first);
    const source = (await f.state()).comments[0].source;
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: (await f.thread(first)).basis, mission: null, mission_revision: null, title: 'Evidence', intent: 'Decide from the shown page.', source, reason: 'Interpret the original request' });
    const thread = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: (await f.thread(first)).basis, mission: goal.result.object, mission_revision: 1, title: 'Evidence work', requirements: 'The commander judges the evidence.', consumer: 'commander', session: 'fixture-codex' })).result.object as string;
    const evidence_html = '<!doctype html><html><body><h1>Evidence title</h1><script>window.__p=1;try{localStorage.setItem("x","y")}catch(e){window.__blocked=1}try{document.body.insertAdjacentHTML("beforeend","<p>SCRIPT RAN</p>")}catch(e){}</script></body></html>';
    const asked = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Is this evidence enough?', options: ['Yes', 'No'], respondent: 'commander', affects: [], supersedes: null, evidence_html });
    const question = (asked as { key: string }).key;
    const address = `/agent-company/ac/mission:${goal.result.object}/${thread}`;
    let reads = 0;
    await page.route('**/evidence/**', route => { reads += 1; return reads === 1 ? route.fulfill({ status: 500, body: 'down' }) : route.continue(); });
    await page.goto(`${f.origin}${address}?decision=${question}`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const card = pane.locator(`[data-decision-target="${question}"]`);
    const frame = card.locator('iframe.evidence-frame');
    // A failed read waits for Retry: no second request until it is pressed.
    await expect(card.getByText('Evidence unavailable.')).toBeVisible();
    await page.waitForTimeout(1500);
    expect(reads).toBe(1);
    await card.getByRole('button', { name: 'Retry', exact: true }).click();
    await expect(frame).toBeVisible();
    expect(await frame.getAttribute('sandbox')).toBe('');
    expect(await frame.getAttribute('srcdoc')).toContain('Evidence title');
    await expect(frame.contentFrame()!.getByText('Evidence title', { exact: true })).toBeVisible();
    await expect(frame.contentFrame()!.getByText('SCRIPT RAN', { exact: false })).toHaveCount(0);
    await expect(card.getByText('Static evidence page')).toBeVisible();
    expect(reads).toBe(2);
    expect(await page.evaluate(() => Object.keys(window).filter(k => k.startsWith('__p')))).toEqual([]);
    // The address opens at the first line, not the conversation bottom.
    const firstLineTop = await card.evaluate(el => el.getBoundingClientRect().top);
    expect(firstLineTop).toBeGreaterThanOrEqual(-50);
    expect(firstLineTop).toBeLessThan(400);
    await page.screenshot({ path: info.outputPath('decision-evidence-390x844.png') });

    const both = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Should I also move the backup?', options: ['Yes', 'No'], respondent: 'commander', affects: [], supersedes: null, grounds: 'Markdown note.', images: [], evidence_html });
    const bothId = (both as { key: string }).key;
    await page.goto(`${f.origin}/agent-company/`);
    await f.whole(page);
    const list = page.locator(`[data-decision="${bothId}"]`);
    await expect(list).not.toContainText(/evidence page|Markdown note/);
    expect(await page.locator('[data-decision]').evaluateAll(nodes => nodes.map(node => node.getAttribute('data-decision')))).toEqual([bothId]);
    await expect(list.getByRole('link', { name: 'Read grounds' })).toHaveCount(1);
    await list.getByRole('link', { name: 'Read grounds' }).tap();
    const combined = page.locator(`[data-decision-target="${bothId}"]`);
    await expect(combined.getByText('Markdown note.')).toBeVisible();
    await expect(combined.locator('iframe')).toHaveAttribute('srcdoc', /Evidence title/);
    await combined.getByRole('button', { name: 'Hide grounds' }).tap();
    const draft = combined.getByLabel('Your answer', { exact: true });
    await draft.fill('Still considering it.');
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'A detail arrived while reading.' });
    await expect(pane.getByText('A detail arrived while reading.')).toBeVisible();
    await expect(draft).toBeFocused();
    await expect(draft).toHaveValue('Still considering it.');
    await expect(combined.locator('.grounds')).toHaveCount(0);
    await page.goto(`${f.origin}${address}?decision=${question}`);
    // A message arriving afterwards does not pull the view back to the bottom.
    await f.apply('commander', { operation: 'comment', thread, body: 'A later message.' });
    await expect(pane.getByText('A later message.')).toBeAttached();
    const afterTop = await card.evaluate(el => el.getBoundingClientRect().top);
    expect(afterTop).toBeGreaterThanOrEqual(-50);
    expect(afterTop).toBeLessThan(400);
  } finally { await phone.close(); await f.close(); }
});

test('opening grounds in the current conversation keeps the question visible as evidence arrives', async ({ page }) => {
  const f = new Fixture();
  let release!: () => void;
  const held = new Promise<void>(resolve => release = resolve);
  try {
    await f.start();
    await page.setViewportSize({ width: 1280, height: 800 });
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Review the first run', session: 'fixture-codex' })).result.thread;
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Is the quick start ready?', options: ['Yes', 'No'], respondent: 'commander', affects: [], supersedes: null, evidence_html: '<p>Quick start</p>' });
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    await page.locator(`[data-recent="${thread}"]`).click();
    const plain = page.url();
    const question = page.locator('[data-decision-target]');
    await expect(question).toBeVisible();
    const field = page.getByRole('textbox', { name: 'Message', exact: true });
    await field.fill('Unfinished reply');
    await page.route('**/evidence/**', async route => { await held; await route.continue(); });
    await page.locator('[data-decision] .grounds').click();
    await expect(question.getByText('Loading evidence…')).toBeInViewport();
    const line = question.getByText('Is the quick start ready?', { exact: true });
    await expect(line).toBeInViewport();
    const top = (await line.boundingBox())!.y;
    release();
    await expect(question.locator('iframe.evidence-frame')).toBeVisible();
    await expect.poll(async () => (await line.boundingBox())!.y).toBeCloseTo(top, 0);
    await expect(field).toHaveValue('Unfinished reply');
    const linked = page.url();
    expect(linked).toContain('?decision=');
    await page.locator(`[data-recent="${thread}"]`).click();
    await expect(page).toHaveURL(plain);
    const gap = () => page.locator('.pane-body').evaluate(el => el.scrollHeight - el.clientHeight - el.scrollTop);
    await expect.poll(gap).toBeLessThanOrEqual(1);
    await expect(field).toHaveValue('Unfinished reply');
    await page.goBack();
    await expect(page).toHaveURL(linked);
    await expect(line).toBeInViewport();
    await page.goForward();
    await expect(page).toHaveURL(plain);
    await expect.poll(gap).toBeLessThanOrEqual(1);
    await page.reload();
    await expect(field).toHaveValue('Unfinished reply');
    await expect(question.locator('.grounds')).toHaveCount(0);
  } finally { release(); await f.close(); }
});

const changedJudgeSeatRows = readFileSync(new URL('./fixtures/judge-rule-changes.txt', import.meta.url), 'utf8');

async function changedRowsProblems(card: Locator) {
  return card.evaluate(root => {
    const problems: string[] = [];
    const table = root.querySelector<HTMLTableElement>('.rule-changes-html table');
    if (!table) return ['table-missing'];
    const view = window.visualViewport;
    const initial = {
      left: view?.offsetLeft ?? 0,
      top: view?.offsetTop ?? 0,
      right: (view?.offsetLeft ?? 0) + (view?.width ?? innerWidth),
      bottom: (view?.offsetTop ?? 0) + (view?.height ?? innerHeight),
    };
    const shown = (element: Element) => {
      const style = getComputedStyle(element);
      if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') return false;
      return typeof element.checkVisibility === 'function'
        ? element.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })
        : true;
    };
    const clipped = (element: Element) => {
      const box = element.getBoundingClientRect();
      if (!shown(element) || box.width <= 0 || box.height <= 0) return false;
      let left = initial.left;
      let top = initial.top;
      let right = initial.right;
      let bottom = initial.bottom;
      for (let parent = element.parentElement; parent; parent = parent.parentElement) {
        const style = getComputedStyle(parent);
        const clipX = style.overflowX !== 'visible' && style.overflowX !== 'clip';
        const clipY = style.overflowY !== 'visible' && style.overflowY !== 'clip';
        const bounds = parent.getBoundingClientRect();
        if (style.overflowX === 'clip' || clipX) {
          left = Math.max(left, bounds.left);
          right = Math.min(right, bounds.right);
        }
        if (style.overflowY === 'clip' || clipY) {
          top = Math.max(top, bounds.top);
          bottom = Math.min(bottom, bounds.bottom);
        }
      }
      return box.left >= left - 0.5 && box.top >= top - 0.5 && box.right <= right + 0.5 && box.bottom <= bottom + 0.5;
    };
    if (!clipped(table)) problems.push('table-outside-visible-area');
    for (const cell of table.querySelectorAll('th, td')) {
      if (!clipped(cell)) problems.push('cell-outside-visible-area');
      if (cell.scrollWidth > cell.clientWidth) problems.push('cell-overflows-horizontally');
    }
    const choices = [...root.querySelectorAll<HTMLButtonElement>('.options button')];
    if (choices.length < 2) problems.push('choices-missing');
    if (choices.some(choice => !clipped(choice))) problems.push('choice-outside-visible-area');
    return [...new Set(problems)];
  });
}

test('an installation decision shows only the changed judge-seat rows on one phone screen', async ({ browser }, info) => {
  test.setTimeout(3 * 240000);
  const f = new Fixture();
  const rules = changedRuleRepository();
  f.acCheckout = rules.repo;
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await phone.newPage();
  try {
    await f.start();
    await f.connect(page);
    const first = await f.say(page, 'Make the judge-seat rule visible when installation changes it.');
    await f.enroll(); await f.frame(first);
    const source = (await f.state()).comments[0].source;
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: (await f.thread(first)).basis, mission: null, mission_revision: null, title: 'Read changing rules', intent: 'Recognize changed rule rows before installing.', source, reason: 'Interpret the request' });
    const thread = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: (await f.thread(first)).basis, mission: goal.result.object, mission_revision: 1, title: 'Read changing rules', requirements: 'Changed rows fit one phone screen.', consumer: 'commander', session: 'fixture-codex' })).result.object as string;
    const base = execFileSync('git', ['rev-parse', 'HEAD^'], { cwd: rules.repo, encoding: 'utf8' }).trim();
    const evidence = JSON.parse(execFileSync(resolve('../target/debug/ac'), ['workspace', 'rule-evidence', base, rules.head], { cwd: rules.repo, encoding: 'utf8' }));
    expect(evidence.observation).toBe(`${changedJudgeSeatRows}\n※ 호출 코드 1곳도 바뀜(표에 없음)\n`);
    const head = evidence.reference.split(':').at(-1);
    expect(head).not.toBe(rules.head);
    const take = await f.apply('fixture-codex', { operation: 'take', task: thread, expected: (await f.thread(thread)).basis.task!.expected });
    const report = await f.apply('fixture-codex', { operation: 'report', task: thread, expected: (await f.thread(thread)).basis.task!.expected, sortie: take.result.key, summary: 'Compare judge seats.', commit: rules.head, evidence: [evidence] });
    const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    try {
      db.exec('CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL); CREATE TABLE IF NOT EXISTS landing_checks(report TEXT PRIMARY KEY, snapshot TEXT NOT NULL)');
      db.prepare("INSERT INTO landing_progress(task,report,status) VALUES(?,?,'active')").run(thread, report.result.key);
      db.prepare('INSERT INTO landing_checks VALUES(?,?)').run(report.result.key, JSON.stringify({ head, base, ready: false }));
    } finally { db.close(); }
    const asked = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Install this change?', options: [`Install ${head}`, 'Hold'], respondent: 'commander', affects: [], supersedes: null });
    const question = (asked as { key: string }).key;
    await page.goto(`${f.origin}/agent-company/ac/mission:${goal.result.object}/${thread}?decision=${question}`);
    const card = page.locator(`[data-decision-target="${question}"]`);
    const changed = card.locator('.rule-changes-html');
    await expect(changed.getByText('평가자 자리', { exact: true })).toHaveCount(2);
    await expect(changed.locator('tbody tr')).toHaveCount(2);
    await expect(changed).toContainText('소비자의 메인 이력 있음');
    await expect(changed).toContainText('평가자가 현재 메인');
    await expect(changed).toContainText('평가자가 보고자');
    await page.screenshot({ path: info.outputPath('rule-changes-390x844.png') });
    expect(await changedRowsProblems(card)).toEqual([]);
    const longCell = changed.locator('tbody td').nth(3);
    const original = await longCell.evaluate(cell => cell.textContent ?? '');
    await longCell.evaluate(cell => {
      cell.textContent = JSON.stringify({ fields: Object.fromEntries(Array.from({ length: 24 }, (_, index) => [`field_${index}`, 'long value without spaces'])), operation: 'question' });
    });
    expect(await changed.evaluate(table => {
      const element = table.querySelector('table')!;
      const bounds = element.getBoundingClientRect();
      return bounds.left >= 0 && bounds.right <= innerWidth;
    })).toBe(true);
    expect(await changed.locator('tbody td').evaluateAll(cells => cells.every(cell => {
      const bounds = cell.getBoundingClientRect();
      return cell.scrollWidth <= cell.clientWidth + 1 && bounds.left >= 0 && bounds.right <= innerWidth;
    }))).toBe(true);
    await longCell.evaluate((cell, text) => { cell.textContent = text; }, original);
    expect(await changedRowsProblems(card)).toEqual([]);
    await changed.locator('tbody').evaluate(tbody => {
      const row = tbody.querySelector('tr')!;
      for (let index = 0; index < 18; index += 1) tbody.append(row.cloneNode(true));
    });
    expect(await changedRowsProblems(card)).toContain('table-outside-visible-area');
  } finally {
    await phone.close();
    await f.stop();
    rules.cleanup();
  }
});
