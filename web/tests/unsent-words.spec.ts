import { expect, test, type Page } from '@playwright/test';
import { message, open, pane, started, stood, toAnswer, toMessage, turned } from './comment-fixture.ts';
import { recordState } from './workspace-fixture.ts';

test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

const answer = (page: Page) => pane(page).getByLabel('Your answer', { exact: true });
const control = (page: Page, name: string) => pane(page).getByRole('button', { name, exact: true });
const unkept = (page: Page) => pane(page).locator('[data-notice="composer-unkept"]');
const refused = { name: 'x.png', mimeType: 'image/png', buffer: Buffer.from('not an image') };

async function asked(page: Page) {
  const f = await started(page, ['Alpha plan']), thread = (await f.state()).comments[0].thread;
  await f.enroll();
  const question = (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Ship it now?', options: ['Later'], respondent: 'commander', affects: [], supersedes: null }) as { key: string }).key;
  const said = async () => (await f.state()).comments.filter(c => c.thread === thread && c.actor === 'commander').map(c => c.body);
  return { f, thread, question, said };
}
async function heldSave(page: Page, times?: number) {
  const gate = Promise.withResolvers<boolean>(), arrived = Promise.withResolvers<void>();
  await page.route('**/api/drafts/**', async route => {
    if (route.request().method() !== 'PUT') return route.fallback();
    arrived.resolve();
    if (await gate.promise) await route.continue(); else await route.abort('failed');
  }, { times });
  return { arrived: arrived.promise, let: (through: boolean) => gate.resolve(through) };
}

test('a Send that fails after the input turned is called unsent and comes back with its reason', async ({ page }) => {
  const { f, said } = await asked(page);
  let save: Awaited<ReturnType<typeof heldSave>> | undefined;
  try {
    await open(page, 'Alpha plan');
    await turned(page);
    save = await heldSave(page, 1);
    await message(page).fill('Stop the rollout now');
    await pane(page).locator('button.send').tap();
    await save.arrived;
    await toAnswer(page);
    await expect(control(page, 'Message · not sent yet')).toBeVisible();
    save.let(false);
    await expect.poll(() => page.evaluate(() => Object.entries(localStorage).some(([key, text]) => key.startsWith('ac.compose.thread.') && JSON.parse(text).body === 'Stop the rollout now'))).toBe(true);
    await expect(control(page, 'Message · not sent yet')).toBeVisible();
    await page.reload();
    await expect(control(page, 'Message · not sent yet')).toBeVisible();
    await toMessage(page);
    await expect(message(page)).toHaveValue('Stop the rollout now');
    await expect(unkept(page)).toContainText('The written message was not kept; it is still in its input.');
    expect(await said()).toEqual(['Alpha plan']);
    await turned(page);
    await pane(page).locator('button.send').tap();
    await expect.poll(said).toEqual(['Alpha plan', 'Stop the rollout now']);
    await expect(unkept(page)).toHaveCount(0);
  } finally { save?.let(false); await f.closeRouted(page); }
});

test('no choice is sent past words whose save is on its way or failed', async ({ page }) => {
  const { f, said } = await asked(page);
  let save: Awaited<ReturnType<typeof heldSave>> | undefined;
  try {
    await open(page, 'Alpha plan');
    await toAnswer(page);
    save = await heldSave(page, 1);
    await answer(page).fill('Only after the backup');
    await answer(page).press('Control+Enter');
    await save.arrived;
    await (await stood(control(page, 'Later'))).tap();
    await expect(pane(page).locator('[data-notice="question-problem"]')).toContainText('still being saved');
    await toMessage(page);
    await expect(control(page, 'Answer the decision · not sent yet')).toBeVisible();
    save.let(false);
    await expect.poll(() => page.evaluate(() => Object.entries(localStorage).some(([key, text]) => key.startsWith('ac.answer.') && text === 'Only after the backup'))).toBe(true);
    await (await stood(control(page, 'Later'))).tap();
    await expect(answer(page)).toHaveValue('Only after the backup');
    await expect(unkept(page)).toContainText('was not kept');
    expect(await said()).toEqual(['Alpha plan']);
    await (await stood(control(page, 'Later'))).tap();
    await expect.poll(said).toEqual(['Alpha plan', 'Later\n\nOnly after the backup']);
  } finally { save?.let(false); await f.closeRouted(page); }
});

test('words whose save failed stay in reach when their decision is withdrawn, also after a reload', async ({ page }) => {
  const { f, thread, question } = await asked(page);
  let save: Awaited<ReturnType<typeof heldSave>> | undefined;
  try {
    await open(page, 'Alpha plan');
    await toAnswer(page);
    save = await heldSave(page, 1);
    await answer(page).fill('Only after the backup');
    await answer(page).press('Control+Enter');
    await save.arrived;
    await toMessage(page);
    save.let(false);
    await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question, reason: 'Not needed' });
    const left = control(page, 'Words for a closed decision · not sent yet');
    await expect(left).toBeVisible({ timeout: 15000 });
    await page.reload();
    await expect(left).toBeVisible();
    await turned(page);
    await left.tap();
    await expect(pane(page).locator(':scope > .composer textarea.text')).toHaveValue('Only after the backup');
    await turned(page);
    await control(page, 'Send as a message').tap();
    await expect.poll(async () => (await f.state()).comments.some(c => c.body === 'Only after the backup')).toBe(true);
  } finally { save?.let(false); await f.closeRouted(page); }
});

test('a save that succeeds after the input turned away and back leaves nothing called unsent', async ({ page }) => {
  const { f, said } = await asked(page);
  let save: Awaited<ReturnType<typeof heldSave>> | undefined;
  try {
    await open(page, 'Alpha plan');
    await toAnswer(page);
    save = await heldSave(page, 1);
    await answer(page).fill('Only after the backup');
    await answer(page).press('Control+Enter');
    await save.arrived;
    await toMessage(page);
    await toAnswer(page);
    await toMessage(page);
    save.let(true);
    await expect(pane(page).getByRole('group', { name: 'Written message', exact: true })).toContainText('Only after the backup');
    await expect(control(page, 'Answer the decision')).toBeVisible();
    await toAnswer(page);
    await expect(answer(page)).toHaveValue('');
    await toMessage(page);
    await turned(page);
    await pane(page).locator('button.send').tap();
    await expect.poll(said).toEqual(['Alpha plan', 'Only after the backup']);
    await expect(control(page, 'Answer the decision')).toBeVisible();
    expect(await page.evaluate(() => Object.keys(localStorage).filter(key => key.startsWith('ac.answer.')))).toEqual([]);
  } finally { save?.let(false); await f.closeRouted(page); }
});

test('words of a page that closed during their save are counted before their input opens again', async ({ page }) => {
  const { f, thread, question } = await asked(page);
  try {
    await page.evaluate(id => localStorage.setItem(`ac.answer.held.commander.${id}`, JSON.stringify({ keeping: { id: 'never-arrived', body: 'Only after the backup', images: [] } })), question);
    await page.goto(`${f.origin}/agent-company/`);
    const card = page.locator(`[data-decision="${question}"]`);
    await card.locator('a.grounds').tap();
    await expect(card).toContainText('Your saved answer is waiting in the conversation.');
    await expect(card.getByRole('button', { name: 'Later', exact: true })).toHaveCount(0);
    await page.goto(`${f.origin}/agent-company/other/${thread}`);
    await turned(page);
    if (await answer(page).count()) await toMessage(page);
    await expect(control(page, 'Answer the decision · not sent yet')).toBeVisible();
  } finally { await f.closeRouted(page); }
});

test('a Send waiting behind a slow Write says that it was not sent when the input turns', async ({ page }) => {
  const { f, said } = await asked(page);
  let save: Awaited<ReturnType<typeof heldSave>> | undefined;
  try {
    await open(page, 'Alpha plan');
    await turned(page);
    save = await heldSave(page);
    await message(page).fill('First');
    await control(page, 'Write').tap();
    await save.arrived;
    await message(page).fill('Second');
    await pane(page).locator('button.send').tap();
    await toAnswer(page);
    save.let(true);
    await expect(pane(page).getByRole('group', { name: 'Written message', exact: true })).toContainText('First');
    await toMessage(page);
    await expect(message(page)).toHaveValue('Second');
    await expect(unkept(page)).toContainText('This was not sent: the input turned while an earlier message was being saved.');
    expect(await said()).toEqual(['Alpha plan']);
  } finally { save?.let(false); await f.closeRouted(page); }
});

test('a refused image is told once, can be dismissed and neither holds a choice nor asks for the full board', async ({ page }) => {
  const { f, question } = await asked(page);
  try {
    await open(page, 'Alpha plan');
    await toAnswer(page);
    await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(refused);
    const told = pane(page).locator('[data-notice="composer-upload"]');
    await expect(told).toBeVisible();
    await told.getByRole('button', { name: 'Dismiss', exact: true }).tap();
    await expect(told).toHaveCount(0);
    await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(refused);
    await expect(told).toBeVisible();
    await page.goto(`${f.origin}/agent-company/`);
    const card = page.locator(`[data-decision="${question}"]`);
    await card.locator('a.grounds').tap();
    await expect(card.getByRole('button', { name: 'Later', exact: true })).toBeEnabled();
    await expect(card.locator('[data-notice="question-saved-answer"]')).toHaveCount(0);
    await page.locator('.composer input[type=file]').setInputFiles(refused);
    await expect(page.locator('.composer [data-notice="composer-upload"]')).toBeVisible();
    await page.evaluate(() => localStorage.setItem('ac.compose.board.main', JSON.stringify({ body: '', images: [], lost: 'An image did not reach the workspace. Attach it again.' })));
    const reads = recordState(page);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('.composer [data-notice="composer-upload"]')).toBeVisible();
    await page.waitForTimeout(1500);
    expect(new Set(reads.map(read => read.view))).toEqual(new Set(['first']));
    await page.locator('.composer').getByRole('button', { name: 'Dismiss', exact: true }).tap();
    await expect.poll(() => page.evaluate(() => localStorage.getItem('ac.compose.board.main'))).toBeNull();
  } finally { await f.closeRouted(page); }
});

test('two unlabelled sessions of one engine are told apart by their IDs', async ({ page }) => {
  const { f } = await asked(page);
  try {
    const ids = ['ar-1111-20', 'ar-1111-21'], { source } = (await f.state()).comments[0];
    for (const id of ids) {
      await f.apply('commander', { operation: 'register', session: id, engine: 'codex', provider_session: `p-${id}`, label: id });
      await f.apply('commander', { operation: 'grant', session: id, scope: { kind: 'company' }, capabilities: ['work'], source, reason: 'Work' });
    }
    const named = (await f.state()).sessions.filter(s => ids.includes(s.id)).map(s => s.name);
    expect(named.sort()).toEqual(['Codex worker (ar-1111-20)', 'Codex worker (ar-1111-21)']);
    await page.goto(`${f.origin}/agent-company/other`);
    await page.getByRole('button', { name: /Settings/ }).first().tap();
    const grants = page.locator('.company-settings');
    for (const id of ids) await expect(grants.locator('p', { hasText: 'direct grant' }).filter({ hasText: id })).toHaveCount(1);
  } finally { await f.closeRouted(page); }
});
