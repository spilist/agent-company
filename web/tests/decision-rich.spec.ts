import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';
import { readFileSync } from 'node:fs';

const binary = resolve('../target/debug/ac');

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


test('commander sees steps and a one-time vault reveal on the phone, recovers a lost response, and the first screen counts all pending decisions', async ({ browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, permissions: ['clipboard-read', 'clipboard-write'] });
  const page = await phone.newPage();
  const secret = 'fictional-phone-secret-value';
  try {
    await f.start();
    f.env.HOME = f.directory;
    await f.restart();
    await f.connect(page);
    const first = await f.say(page, 'Open the Grok console?');
    await f.enroll(); await f.frame(first);
    execFileSync(binary, ['vault', 'import', 'ac', 'preview'], { input: `GROK_TOKEN='${secret}'\n`, env: { ...process.env, HOME: f.directory } });
    const second = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Choose the Codex profile.', session: null })).result.thread as string;
    const asked = await f.apply('fixture-codex', {
      operation: 'question', thread: first, basis: (await f.thread(first)).basis,
      body: 'Open the Grok console and register the bot.', options: ['했다', '나중에'], respondent: 'commander', affects: [], supersedes: null,
      grounds: 'Use the vault token.', steps: ['Open Tailscale Access controls', 'Add the Grok Bot token'],
      secret: { slug: 'ac', destination: 'preview', name: 'GROK_TOKEN' },
    });
    const question = (asked as { key: string }).key;
    await f.apply('fixture-codex', { operation: 'question', thread: second, basis: (await f.thread(second)).basis, body: 'Switch peer-b to opengateway?', options: ['Keep', 'Switch'], respondent: 'commander', affects: [], supersedes: null });

    await page.goto(`${f.origin}/agent-company/`);
    const decisions = page.getByRole('region', { name: 'Decisions waiting for you', exact: true });
    await expect(decisions.locator('.head')).toContainText('2 waiting');
    const card = decisions.locator(`[data-decision="${question}"]`);
    await expect(card).toContainText('Open the Grok console and register the bot.');
    await expect(card.locator('.preview-steps')).toContainText('Open Tailscale Access controls');
    await expect(card.locator('.preview-steps')).toContainText('Add the Grok Bot token');
    await card.getByRole('link', { name: /Read grounds/ }).click();
    const full = decisions.locator(`[data-decision="${question}"]`);
    await expect(full.locator('.steps')).toContainText('Open Tailscale Access controls');
    await expect(full.locator('.steps')).toContainText('Add the Grok Bot token');
    await expect(full.getByText('Needs vault secret GROK_TOKEN.')).toBeVisible();
    // The server records the reveal and its connection resets, then a recovery arrives cut short.
    let lost = 0;
    await page.route('**/api/secret-reveal', async route => {
      lost += 1;
      if (lost > 2) return route.continue();
      const response = await route.fetch();
      if (lost === 1) return route.abort('connectionreset');
      const body = await response.text();
      expect(body.slice(0, -6)).toContain(secret.slice(0, 8));
      await route.fulfill({ response, body: body.slice(0, -6) });
    });
    const lostLine = 'The response was lost; the secret may have been issued. Tap Recover secret to get it.';
    await full.getByRole('button', { name: 'Reveal secret once', exact: true }).tap();
    await expect(full.getByText(lostLine)).toBeVisible();
    expect((await f.state()).questions.find(q => q.id === question)!.secret_revealed).toBe(true);
    await full.getByRole('button', { name: 'Recover secret', exact: true }).tap();
    await expect(full.getByText(lostLine)).toBeVisible();
    await expect(full.getByText(secret.slice(0, 8))).toHaveCount(0);
    await full.getByRole('button', { name: 'Recover secret', exact: true }).tap();
    await expect(full.getByText(secret, { exact: true })).toBeVisible();
    // Copying is not holding: the value stays and recovery stays open.
    await full.getByRole('button', { name: 'Copy', exact: true }).tap();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(secret);
    await expect(full.getByText(secret, { exact: true })).toBeVisible();
    expect((await f.state()).questions.find(q => q.id === question)!.secret_shown).toBeFalsy();
    expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(secret);
    expect(JSON.stringify(await f.state())).not.toContain(secret);
    await page.screenshot({ path: info.outputPath('commander-secret-revealed-390x844.png') });

    // Reloading before confirming keeps the value recoverable, and the recovery is counted.
    await page.reload();
    const openGrounds = async () => { const card = decisions.locator(`[data-decision="${question}"]`); await expect(card).toContainText('Open the Grok console and register the bot.'); if (await card.getByRole('link', { name: /Read grounds/ }).isVisible()) await card.getByRole('link', { name: /Read grounds/ }).click(); return decisions.locator(`[data-decision="${question}"]`); };
    let again = await openGrounds();
    await expect(again.getByText('Secret GROK_TOKEN waits for you to confirm holding it (recovered 2 times).', { exact: false })).toBeVisible();
    await again.getByRole('button', { name: 'Recover secret', exact: true }).tap();
    await expect(again.getByText(secret, { exact: true })).toBeVisible();
    const confirmed = page.waitForResponse(r => r.url().endsWith('/api/secret-reveal') && r.request().postData()?.includes('"shown"') === true);
    await again.getByRole('button', { name: 'I have it — hide', exact: true }).tap();
    expect((await confirmed).status()).toBe(200);
    await expect(again.getByText(secret, { exact: true })).toHaveCount(0);
    await expect(again.getByText('Secret GROK_TOKEN was already shown once.')).toBeVisible();

    await page.reload();
    await expect(decisions.locator('.head')).toContainText('2 waiting');
    again = await openGrounds();
    await expect(decisions.getByText('Secret GROK_TOKEN was already shown once.')).toBeVisible();
    await expect(decisions.getByText(secret, { exact: true })).toHaveCount(0);
    await expect(again.getByRole('button', { name: 'Recover secret', exact: true })).toHaveCount(0);
    expect(JSON.stringify(await f.state())).not.toContain(secret);
    const reopened = decisions.locator(`[data-decision="${question}"]`);
    await expect(reopened.getByRole('button', { name: 'Copy', exact: true })).toHaveCount(0);
    const answerInConversation = reopened.getByRole('button', { name: 'Answer in the conversation ↗', exact: true });
    if (await answerInConversation.isVisible()) await answerInConversation.click();
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await pane.locator(`[data-decision-target="${question}"]`).getByRole('button', { name: '했다', exact: true }).tap();
    await expect(pane.locator(`[data-decision-target="${question}"]`)).toContainText('Response recorded');
    await pane.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await expect(decisions.locator('.head')).toContainText('1 waiting');
    expect((await f.state()).questions.find(q => q.id === question)!.state).toBe('answered');

    const workerKey = readFileSync(resolve(f.store, 'credentials/fixture-codex.key'), 'utf8').trim();
    const workerContext = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const workerPage = await workerContext.newPage();
    try {
      await workerPage.goto(`${f.origin}/agent-company/`);
      await workerPage.getByLabel('Access key', { exact: true }).fill(workerKey);
      await workerPage.getByRole('button', { name: 'Connect', exact: true }).click();
      await workerPage.goto(`${f.origin}/agent-company/`);
      const workerDecisions = workerPage.getByRole('region', { name: 'Decisions waiting for you', exact: true });
      await expect(workerDecisions.locator('.head')).toContainText('Commander 1 waiting');
    } finally { await workerContext.close(); }
  } finally { await phone.close(); await f.close(); }
});


test('hiding the value never waits for the network, and another device confirming hides an open value', async ({ browser }) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await phone.newPage();
  const secret = 'fictional-hide-secret-value';
  try {
    await f.start();
    f.env.HOME = f.directory;
    await f.restart();
    await f.connect(page);
    const first = await f.say(page, 'Register the first bot?');
    await f.enroll(); await f.frame(first);
    execFileSync(binary, ['vault', 'import', 'ac', 'preview'], { input: `BOT_TOKEN='${secret}'\n`, env: { ...process.env, HOME: f.directory } });
    const second = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Register the second bot.', session: null })).result.thread as string;
    const ask = async (thread: string, body: string) => ((await f.apply('fixture-codex', {
      operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options: ['했다', '나중에'], respondent: 'commander', affects: [], supersedes: null,
      grounds: 'Use the vault token.', steps: ['Open the bot console'], secret: { slug: 'ac', destination: 'preview', name: 'BOT_TOKEN' },
    })) as { key: string }).key;
    const hidden = await ask(first, 'Register the first bot with its token.');
    const elsewhere = await ask(second, 'Register the second bot with its token.');
    await page.goto(`${f.origin}/agent-company/`);
    const decisions = page.getByRole('region', { name: 'Decisions waiting for you', exact: true });
    const open = async (id: string, body: string) => {
      const card = decisions.locator(`[data-decision="${id}"]`);
      await expect(card).toContainText(body);
      if (await card.getByRole('link', { name: /Read grounds/ }).isVisible()) await card.getByRole('link', { name: /Read grounds/ }).click();
      const full = decisions.locator(`[data-decision="${id}"]`);
      await full.getByRole('button', { name: 'Reveal secret once', exact: true }).tap();
      await expect(full.getByText(secret, { exact: true })).toBeVisible();
      return full;
    };

    const one = await open(hidden, 'Register the first bot with its token.');
    await page.route('**/api/secret-reveal', async route => {
      if (!route.request().postData()?.includes('"shown"')) return route.continue();
      await route.abort('connectionreset');
    });
    await one.getByRole('button', { name: 'I have it — hide', exact: true }).tap();
    await expect(one.getByText('Hidden here. The confirmation may not have reached the server, so Recover stays available until it does.')).toBeVisible();
    await expect(one.getByText(secret, { exact: true })).toHaveCount(0);
    expect((await f.state()).questions.find(q => q.id === hidden)!.secret_shown).toBeFalsy();
    await page.unroute('**/api/secret-reveal');
    await one.getByRole('button', { name: 'Recover secret', exact: true }).tap();
    await expect(one.getByText(secret, { exact: true })).toBeVisible();
    await one.getByRole('button', { name: 'I have it — hide', exact: true }).tap();
    await expect(one.getByText('Secret BOT_TOKEN was already shown once.')).toBeVisible();

    const two = await open(elsewhere, 'Register the second bot with its token.');
    const confirmed = await fetch(`${f.origin}/agent-company/api/secret-reveal`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${f.token}` }, body: JSON.stringify({ question: elsewhere, step: 'shown' }) });
    expect(confirmed.status).toBe(200);
    await f.apply('commander', { operation: 'comment', thread: second, body: 'Confirmed on the other phone.' });
    await expect(two.getByText('Secret BOT_TOKEN was already shown once.')).toBeVisible();
    await expect(page.getByText(secret, { exact: true })).toHaveCount(0);
  } finally { await phone.close(); await f.close(); }
});
