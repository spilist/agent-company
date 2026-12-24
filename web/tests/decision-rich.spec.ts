import { test, expect } from '@playwright/test';
import { join } from 'node:path';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { stood } from './comment-fixture.ts';
import { Fixture, workspaceTest } from './workspace-fixture.ts';
import { oneLine, readMessage } from '../src/messageText.ts';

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
    await expect(pane.getByRole('article', { name: 'Message from main' }).getByText('Move to the new workspace now?', { exact: true })).toBeVisible();
    const card = pane.locator(`[data-decision-target="${question}"]`);
    await expect(card.locator('.grounds-html').getByText('Workspace', { exact: true })).toBeVisible();
    await expect(card.locator('.grounds-html table')).toBeVisible();
    await expect(card.getByRole('button', { name: /redo/i })).toHaveCount(0);
    expect(await card.locator('.grounds-html').evaluate(el => el.innerHTML)).not.toContain('<script');
    await page.screenshot({ path: info.outputPath('decision-grounds-390x844.png') });

    // A choice and an opinion travel together.
    await pane.getByLabel('Your answer', { exact: true }).fill('After the backup is ready.');
    await (await stood(card.getByRole('button', { name: 'Move now', exact: true }))).tap();
    await expect(card.getByText('Response recorded')).toBeVisible();
    const answered = await f.state();
    const answerId = answered.questions.find(q => q.id === question)!.answer!;
    expect([answered.comments.find(c => c.id === answerId)!.body]).toEqual(['Move now\n\nAfter the backup is ready.']);

    // An opinion sent alone stays in the conversation and the question stays open.
    const second = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Keep the old backup?', options: ['Keep it'], respondent: 'commander', affects: [], supersedes: null });
    const secondId = (second as { key: string }).key;
    await page.goto(`${f.origin}${address}?decision=${secondId}`);
    await expect(pane.getByRole('article', { name: 'Message from main' }).getByText('Keep the old backup?', { exact: true })).toBeVisible();
    const field = pane.getByLabel('Your answer', { exact: true });
    const post = pane.getByRole('button', { name: 'Note only', exact: true });
    const hide = pane.getByRole('button', { name: 'Hide keyboard', exact: true });
    await field.tap();
    await field.fill('Yes, keep it for a week.');
    const actions = pane.locator('[data-decision-composer] .row button');
    await expect(actions).toHaveCount(6);
    expect(await actions.evaluateAll(nodes => new Set(nodes.map(el => Math.round(el.getBoundingClientRect().top))).size)).toBe(1);
    await expect(hide).toHaveCount(1);
    await post.tap();
    await expect(hide).toHaveCount(0);
    await expect(field).toHaveValue('');
    await expect(pane.locator('.target .aim')).toBeFocused();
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
    const draft = pane.getByLabel('Your answer', { exact: true });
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
    const field = page.getByRole('textbox', { name: 'Your answer', exact: true });
    await page.getByRole('button', { name: 'Answer the decision', exact: true }).click();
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

for (const [name, rows] of [['judge-rule-changes', 2], ['real-row', 2]] as const) {
  test(`an installation decision shows ${name} whole beside both choices on one phone screen`, async ({ browser }, info) => {
    const f = new Fixture();
    const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const page = await phone.newPage();
    try {
      await f.start();
      await f.connect(page);
      const first = await f.say(page, 'Show which rules an installation changes.');
      await f.enroll(); await f.frame(first);
      const source = (await f.state()).comments[0].source;
      const goal = await f.apply('fixture-codex', { operation: 'interpret', thread: first, basis: (await f.thread(first)).basis, mission: null, mission_revision: null, title: 'Read changing rules', intent: 'Recognize changed rows before installing.', source, reason: 'Interpret the request' });
      const thread = (await f.apply('fixture-codex', { operation: 'work', thread: first, basis: (await f.thread(first)).basis, mission: goal.result.object, mission_revision: 1, title: 'Read changing rules', requirements: 'Changed rows fit one phone screen.', consumer: 'commander', session: 'fixture-codex' })).result.object as string;
      const [base, head] = ['b'.repeat(40), '0123456789'.repeat(4)];
      const observation = readFileSync(new URL(`./fixtures/${name}.txt`, import.meta.url), 'utf8');
      const commit = 'c'.repeat(40);
      const take = await f.apply('fixture-codex', { operation: 'take', task: thread, expected: (await f.thread(thread)).basis.task!.expected });
      const report = await f.apply('fixture-codex', { operation: 'report', task: thread, expected: (await f.thread(thread)).basis.task!.expected, sortie: take.result.key, summary: 'Compare the rules.', commit, evidence: [{ reference: `ac:rule-changes:${base}:${head}:${commit}`, observation }] });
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
      const section = card.getByRole('region', { name: 'Changed rule rows' });
      await expect(section.locator('tbody tr')).toHaveCount(rows);
      const pane = (await page.locator('.pane-body').boundingBox())!;
      const outside = () => card.evaluate((root, bottom) => [...root.querySelectorAll('.rule-changes :is(h3, p, th, td), .options button')]
        .filter(part => {
          const box = part.getBoundingClientRect();
          return box.height === 0 || box.left < 0 || box.right > innerWidth || box.bottom > bottom || part.scrollWidth > part.clientWidth + 1;
        }).map(part => part.textContent), pane.y + pane.height);
      await page.screenshot({ path: info.outputPath(`${name}-390x844.png`) });
      expect(await outside()).toEqual([]);
      await section.locator('tbody').evaluate(body => {
        for (let extra = 0; extra < 3; extra += 1) body.append(body.querySelector('tr')!.cloneNode(true));
      });
      expect(await outside()).not.toEqual([]);
      if (name !== 'real-row') return;
      expect(JSON.stringify((await f.state()).questions)).toContain('조건 추가: 기다리는');
      await section.getByText('Whole table', { exact: true }).click();
      await expect(section.getByText('담당자 본인, 기다리는 선행 과업 없음, 근거 있음')).toBeVisible();
    } finally { await phone.close(); await f.close(); }
  });
}

test('a message keeps what a person typed and reads only clear marks', () => {
  const literal = ['#123 확인', 'spawn_slot_child 와 __init__.py, _private_', 'src/*.ts, lib/*.ts', 'crates/**/*.rs 와 web/**', '*.rs, *.ts', 'f(*args, **kwargs)', '2*3*4 = 24', '$HOME 과 $PATH', 'C:\\_work\\new',
    '제목\n=====', 'arr[0](x)', '[x](javascript:alert(1))', '![그림](shot.png)', '[[ -f a ]]', '>>> print(1)', '  들여쓴 줄\n    더 들여쓴 줄\n끝', '<script>alert(1)</script> <b>굵게</b>',
    'C:\\src\\*.ts', 'C:\\*.ts 와 D:\\*.ts', '\\*별표\\*', '[](https://example.org)', '[x](https://example.org "제목")', '> 90%', '> -3.5', "find . -name '*test*'", 'grep "*foo*"', '2**10 ' + '긴 글 '.repeat(30) + '끝', '****1234****'];
  for (const text of literal) {
    expect(readMessage(text), text).toEqual([{ t: 'p', c: [{ t: 'text', v: text }] }]);
    expect(oneLine(text), text).toBe(text.trim().replace(/\s+/g, ' '));
  }
  for (const [text, preview] of [['| a | b |\n|---|---|\n| **1** | 2 |', 'a · b 1 · 2'], ['1. [ ] 서울\n2. [x] 부산', '1. ☐ 서울 2. ☑ 부산'], ['> 인용\n> 90%', '인용 90%'],
    ['## C #', 'C #'], ['```\n**a**\n```', '**a**'], ['[안내](docs/A.md) [값](a/b)', '안내 [값](a/b)']]) expect(oneLine(text), text).toBe(preview);
  for (const text of ['**확인했습니다.** 다음', '**말:** 다음', '**확인했습니다.**다음', '이것은**중요**합니다', '**“말”**은 **`코드`**를', '**/srv/a** 와 **읽기**/**쓰기**']) {
    const [block] = readMessage(text);
    expect(block.t === 'p' && block.c.filter(n => n.t === 'strong').length, text).toBeGreaterThan(0);
    expect(oneLine(text), text).toBe(text.replace(/\*\*|`/g, ''));
  }
  for (const [text, ...marks] of [['- 250 tokens', '-'], ['- 100 USD (fee)', '-'], ['1000 USD\n- 100 USD\n= 900 USD', '-'], ['- $100', '-'], ['- 5°C', '-'], ['2026. 계획', '2026.'], ['$1000\n- $100\n= $900', '-'], ['+ cargo build', '+'], ['* a\n  - b', '*'], ['01. 서울', '01.'], ['1) 첫째', '1)'], ['2026. 12. 24. 회의', '2026.'], ['- 1. 하나', '-'], ['3. 셋\n5. 다섯', '3.', '5.']]) {
    expect(readMessage(text).flatMap(b => b.t === 'list' ? [b.items.map(item => item.mark)] : []), text).toEqual([marks]);
    expect(oneLine(text), text).toBe(text.replace(/\s+/g, ' '));
  }
  expect(readMessage('표:\n| a | b |\n|---|---|\n| 1 | 2 | 3 |').map(b => b.t)).toEqual(['p', 'table']);
  expect(readMessage('| a | b |\n|---|---|\n| 1 | 2 |\ngit log | head')).toMatchObject([{ t: 'table' }, { t: 'p', c: [{ t: 'text', v: 'git log | head' }] }]);
  expect(readMessage('> 90%\n> 기준')).toMatchObject([{ t: 'p', c: [{ t: 'text', v: '> 90%' }] }, { t: 'quote' }]);
  expect(readMessage('>\n> 인용').map(b => b.t)).toEqual(['quote']);
  expect(oneLine('## 순서\n[설명서](https://example.com) 와 `a_b`')).toBe('순서 설명서 와 a_b');
  const heavy = '**`['.repeat(16_000);
  expect(readMessage(heavy)).toEqual([{ t: 'p', c: [{ t: 'text', v: heavy }] }]);
});

workspaceTest('a sent message is drawn safely, scrolls inside itself on a phone and is edited as written', async ({ page, workspace: f }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const body = '**확인했습니다.** 다음\n둘째 줄\n\n## 순서\n- docs/Development.md\n- `docs/Roadmap.md`\n\n| ' + '긴이름 | '.repeat(12) + '\n|' + '---|'.repeat(12) + '\n\n```sh\n' + 'x'.repeat(300) + '\ndocs/Install.md\n```\n\n<img src=x onerror="window.injected=1"> [여기](https://example.com/a) [나쁨](javascript:window.injected=1)';
  const created = await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: null });
  await f.openAuthenticated(page, '/agent-company/other/' + created.result.thread);
  const message = page.locator('.message').first(), prose = message.locator('.prose');
  await expect(page.locator('.pane > h2')).toHaveText(/^확인했습니다\. 다음 둘째 줄/);
  await expect(prose.locator('strong')).toHaveText('확인했습니다.');
  await expect(prose.locator('li')).toHaveText(['- docs/Development.md', '- docs/Roadmap.md']);
  expect(await prose.locator('ul').evaluate(el => { getSelection()!.selectAllChildren(el); return getSelection()!.toString().trim(); })).toBe('- docs/Development.md\n- docs/Roadmap.md');
  await expect(prose.getByRole('list').getByRole('listitem')).toHaveCount(2);
  await expect(prose.locator('a[data-reader]')).toHaveText(['docs/Development.md', 'docs/Roadmap.md', 'docs/Install.md']);
  await expect(prose.locator('a:not([data-reader])')).toHaveAttribute('href', 'https://example.com/a');
  await expect(prose).toContainText('<img src=x onerror="window.injected=1"> 여기 [나쁨](javascript:window.injected=1)');
  await expect(prose.locator('img, script')).toHaveCount(0);
  expect(await page.evaluate(() => 'injected' in window)).toBe(false);
  expect(await prose.locator('p').first().innerText()).toBe('확인했습니다. 다음\n둘째 줄');
  for (const wide of [prose.locator('pre'), prose.locator('.table')]) expect(await wide.evaluate(el => el.scrollWidth > el.clientWidth)).toBe(true);
  expect(await page.evaluate(() => [document.documentElement, document.querySelector('.pane-body')!].map(el => el.scrollWidth - el.clientWidth))).toEqual([0, 0]);
  await message.getByRole('button', { name: 'Edit', exact: true }).click();
  await expect(message.getByRole('textbox', { name: 'Edit message', exact: true })).toHaveValue(body);
});

workspaceTest.describe('a question and its grounds', () => {
  workspaceTest.use({ workspaceSessions: ['fixture-codex', 'fixture-claude'] });
  workspaceTest('show types, HTML and line ends as written', async ({ page, workspace: f }) => {
    const body = 'Use Vec<T> here?\n<b>둘째</b> 줄\n\n1. [ ] **서울**\n2. [x] 부산';
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: '질문', session: null })).result.thread as string;
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options: ['Yes'], respondent: 'commander', affects: [], supersedes: null, grounds: 'Vec<T> <i>raw</i>\n\n**근거**', images: [] });
    await f.openAuthenticated(page);
    const card = page.locator('[data-decision]');
    await expect(card.locator('.ask')).toHaveText('Use Vec<T> here? <b>둘째</b> 줄 1. ☐ 서울 2. ☑ 부산');
    await card.locator('a.grounds').click();
    const shown = page.locator('[data-decision-target]').first();
    expect(await shown.locator('.prose p').first().innerText()).toBe('Use Vec<T> here?\n<b>둘째</b> 줄');
    await expect(shown.locator('.prose strong').first()).toHaveText('서울');
    await expect(shown.locator('ol > li')).toHaveText(['1. ☐ 서울', '2. ☑ 부산']);
    for (const [i, name] of ['Not done', 'Done'].entries()) await expect(shown.locator('ol > li').nth(i).getByRole('img', { name, exact: true })).toBeVisible();
    await expect(shown.locator('ol > li').first()).toHaveCSS('list-style-type', 'none');
    await expect(shown.locator('.grounds-html')).toContainText('Vec<T> <i>raw</i>');
    await expect(shown.locator('.grounds-html i, .prose b')).toHaveCount(0);
  });
});
