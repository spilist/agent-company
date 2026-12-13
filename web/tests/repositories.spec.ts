import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

for (const width of [390, 1280]) test(`one goal shows the repository of its other work at ${width}px`, async ({ browser }, info) => {
  const page = await browser.newPage({ viewport: { width, height: 844 }, hasTouch: width === 390, isMobile: width === 390 });
  const f = new Fixture();
  try {
    await f.start();
    await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'The terminal belongs to another repository.' });
    const title = 'Reach a running worker';
    await f.apply('commander', { operation: 'open', title, body: 'Follow the board link to the terminal.', requirements: 'Show the link.', session: null, consumer: 'fixture-claude' });
    await f.enroll();
    const initial = f.show();
    const thread = initial.comments[0].thread;
    const mission = initial.goals[0].mission;
    const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission, mission_revision: 1, repository: 'overlord', title: 'Open the terminal', requirements: 'Select the right pane.', consumer: 'fixture-claude', session: null })).result.object;
    const view = f.show();
    expect(view.goals.map(g => g.repository)).toEqual(['ac']);
    expect(view.goals[0].work.map(w => w.repository)).toEqual(['ac', 'overlord']);
    const workThread = view.threads.find(t => t.target.kind === 'task' && t.target.id === task)!.id;
    await f.apply('fixture-codex', {
      operation: 'frame', thread: workThread, basis: f.thread(workThread).basis, title: 'Terminal handoff',
      summary: 'The terminal opens from the board.', next: 'Check the return trip.', attention: 'none',
      links: [{ kind: 'task', id: initial.goals[0].work[0].task }], evidence: [],
    });
    await f.connect(page);
    const goal = page.locator(`[data-goal="${mission}"]`);
    await expect(goal.locator(`[data-task="${task}"]`)).toContainText('overlord');
    await expect(goal.locator(`[data-task="${initial.goals[0].work[0].task}"]`)).not.toContainText(/\b(?:ac|overlord)\b/);
    await page.screenshot({ path: info.outputPath(`goal-${width}.png`) });
    await goal.getByRole('link', { name: title }).click();
    const row = page.locator('.work').filter({ hasText: 'Open the terminal' });
    await expect(row).toContainText('overlord');
    await expect(row).toBeInViewport();
    await page.screenshot({ path: info.outputPath(`work-${width}.png`) });
    await row.getByRole('button').click();
    await expect(page).toHaveURL(`${f.origin}/agent-company/ac/mission:${mission}/${workThread}`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await pane.getByText('Related context · 1').click();
    const related = pane.getByRole('button', { name: /^Open .* board/ });
    await expect(related).toBeVisible();
    expect((await related.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    if (width === 390) await related.tap();
    else await related.click();
    await expect(page).toHaveURL(`${f.origin}/agent-company/ac/mission:${mission}`);
  } finally { await page.close(); await f.close(); }
});

test('the company gathers every repository, a repository zooms in at its own address and an old board address lands on the same place under its repository', async ({ page, browser }) => {
  test.setTimeout(120000);
  const f = new Fixture(); f.commanderLogin = undefined;
  try {
    await f.start();
    await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Overlord is the second repository' });
    const root = `${f.origin}/agent-company/`;
    await f.apply('commander', { operation: 'open', title: 'Name the panes', body: 'Name the panes of every machine.', requirements: '1. Each pane has a name.', session: null, consumer: 'fixture-claude', repository: 'overlord' });
    await f.apply('commander', { operation: 'open', title: 'Keep the board', body: 'Keep the board readable.', requirements: '1. The board reads.', session: null, consumer: 'fixture-claude' });
    const view = f.show();
    const goal = (title: string) => view.goals.find(g => g.title === title)!;
    expect(goal('Name the panes').repository).toBe('overlord');
    expect(goal('Keep the board').repository).toBe('ac');
    const task = (title: string) => view.threads.find(t => t.target.kind === 'task' && t.target.id === goal(title).work[0].task)!.id;

    await f.connect(page);
    await expect(page).toHaveURL(root);
    for (const slug of ['ac', 'overlord']) await expect(page.getByRole('region', { name: `${slug} repository`, exact: true })).toBeVisible();
    for (const slug of ['ac', 'overlord']) await expect(page.getByRole('region', { name: `${slug} repository`, exact: true })).toContainText('1 open goal');
    await expect(page.getByRole('region', { name: 'ac repository', exact: true })).not.toContainText('Keep the board');
    await expect(page.getByRole('region', { name: 'overlord repository', exact: true })).not.toContainText('Name the panes');

    await page.getByRole('region', { name: 'overlord repository', exact: true }).getByRole('link', { name: 'overlord', exact: true }).click();
    await expect(page).toHaveURL(`${root}overlord`);
    await expect(page.getByRole('heading', { level: 1, name: 'overlord', exact: true })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Name the panes whiteboard', exact: true })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Keep the board whiteboard', exact: true })).toHaveCount(0);
    await expect(page.getByRole('region', { name: 'Terminals whiteboard', exact: true })).toBeVisible();
    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'overlord', exact: true })).toBeVisible();

    await page.getByRole('link', { name: 'Name the panes', exact: true }).first().click();
    await expect(page).toHaveURL(`${root}overlord/mission:${goal('Name the panes').mission}`);
    await page.locator(`article[data-thread="${task('Name the panes')}"] .note-content`).click();
    const post = `overlord/mission:${goal('Name the panes').mission}/${task('Name the panes')}`;
    await expect(page).toHaveURL(`${root}${post}`);

    // An address of the company's earlier shape lands on the same post-it and is replaced by the new one.
    const phone = await browser.newContext({ extraHTTPHeaders: {} }).then(c => c.newPage());
    await phone.goto(root);
    await phone.getByLabel('Access key', { exact: true }).fill(f.token);
    await phone.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(phone.getByRole('region', { name: 'ac repository', exact: true })).toBeVisible();
    await phone.goto(`${root}mission:${goal('Name the panes').mission}/${task('Name the panes')}`);
    await expect(phone.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('Name the panes');
    await expect(phone).toHaveURL(`${root}${post}`);
    await phone.goto(`${root}mission:${goal('Keep the board').mission}`);
    await expect(phone).toHaveURL(`${root}ac/mission:${goal('Keep the board').mission}`);
    await expect(phone.getByRole('heading', { level: 1, name: 'Keep the board', exact: true })).toBeVisible();
    await phone.goto(`${root}ac`);
    await expect(phone.getByRole('heading', { level: 1, name: 'ac', exact: true })).toBeVisible();
    await phone.goto(`${root}nowhere`);
    await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toBeVisible();
    await phone.goto(`${root}overlord/mission:${goal('Keep the board').mission}`);
    await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toBeVisible();

    // The main links list each repository's documents under its own name.
    await phone.goto(root);
    await phone.getByRole('button', { name: 'Links', exact: true }).click();
    const tree = phone.getByRole('navigation', { name: 'Reading' });
    await tree.getByText('Documents', { exact: true }).click();
    await tree.getByText('overlord / docs', { exact: true }).click();
    await expect(tree.getByText('The panes of every machine.')).toBeVisible();
    await tree.getByRole('link', { name: 'Panes.md' }).click();
    await expect(phone.getByRole('article', { name: 'Repository document' })).toContainText('The panes of every machine.');
    await expect(phone).toHaveURL(root + '?read=file&repo=overlord&path=docs%2FPanes.md');
    await phone.getByRole('link', { name: '← Links' }).click();
    await expect(tree).toBeVisible();
  } finally { await f.close(); }
});

test('repository release request waits for settings and carries the verified revision on a phone', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 844 });
    await f.connect(page);
    await page.getByRole('region', { name: 'ac repository' }).getByRole('link', { name: 'ac', exact: true }).click();
    await page.getByText('Release targets and settings').click();
    await page.getByRole('button', { name: 'Add target' }).click();
    await page.getByLabel('Destination', { exact: true }).fill('preview');
    await page.getByLabel('Execution host').fill('fixture-host');
    await page.getByLabel('Executor session').selectOption('fixture-codex');
    await page.getByRole('button', { name: 'Add setting' }).click();
    await page.getByLabel('Setting name').fill('SITE');
    const save = page.getByRole('button', { name: 'Save target' });
    await save.click();
    const request = page.getByRole('button', { name: 'Request release to preview' });
    await expect(request).toBeDisabled();
    await page.getByRole('button', { name: 'Edit target' }).click();
    await page.getByRole('checkbox', { name: 'Ready', exact: true }).check();
    await save.click();
    await expect(request).toBeEnabled();
    const revision = 'a'.repeat(40);
    await page.getByLabel('Verified commit').fill(revision);
    await request.click();
    await expect(page.getByText(revision)).toBeVisible();
    expect(f.show().repositories[0].release_targets?.preview).toMatchObject({
      revision, host: 'fixture-host', executor: 'fixture-codex', status: 'requested', settings: { SITE: true }
    });
    await page.getByRole('button', { name: 'Withdraw request to preview' }).click();
    await expect(request).toBeEnabled();
    expect(f.show().repositories[0].release_targets?.preview.status).toBe('idle');
  } finally { await f.close(); }
});
