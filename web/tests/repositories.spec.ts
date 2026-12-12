import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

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
