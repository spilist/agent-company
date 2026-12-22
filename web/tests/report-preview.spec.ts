import { test as base, expect } from '@playwright/test';
import { kept, message, pane, shot, sizes, started } from './comment-fixture.ts';
import { recordState } from './workspace-fixture.ts';

const test = base.extend<{ fixture: Awaited<ReturnType<typeof started>> }>({
  fixture: async ({ page }, use) => {
    const f = await started(page);
    try { await use(f); } finally { await f.closeRouted(page); }
  },
});

const commit = '0123456789abcdef0123456789abcdef01234567';

const [name, width, height, touch] = sizes[0];

test.describe(name, () => {
  test.use({ viewport: { width, height }, hasTouch: touch });

  test('a report card previews its own commit or fails visibly, and shows the replies recorded on that report', async ({ page, fixture: f }, info) => {
    test.setTimeout(60000);
    await f.enroll();
    // A report with a commit, and a report without one: each card draws only its own state.
    const withCommit = (await f.apply('fixture-codex', { operation: 'open', title: 'Report with a screen change', body: 'Report with a screen change.', requirements: 'Show the screen.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
    const takeA = await f.apply('fixture-codex', { operation: 'take', task: withCommit, expected: (await f.thread(withCommit)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: withCommit, expected: (await f.thread(withCommit)).basis.task!.expected, sortie: takeA.result.key, summary: 'Changed the screen.', evidence: [{ reference: 'browser fixture', observation: 'Screen changed.' }], commit });
    const withoutCommit = (await f.apply('fixture-codex', { operation: 'open', title: 'Report without a screen change', body: 'Report without a screen change.', requirements: 'Show the words.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
    const takeB = await f.apply('fixture-codex', { operation: 'take', task: withoutCommit, expected: (await f.thread(withoutCommit)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: withoutCommit, expected: (await f.thread(withoutCommit)).basis.task!.expected, sortie: takeB.result.key, summary: 'Only words.', evidence: [{ reference: 'browser fixture', observation: 'No screen change.' }], commit: null });
    const reportA = (await f.state()).journal.tasks.find(t => t.id === withCommit)!.reports[0].id;

    // The fixture serves without overlord, so the commit cannot be reached: the card
    // fails visibly instead of borrowing another screen or an earlier success.
    await f.zoom(page, 'Report with a screen change');
    await page.locator(`article[data-thread="${withCommit}"]`).click();
    const card = pane(page).locator('.report-card');
    await expect(card).toContainText('Changed the screen.');
    await expect(card).toContainText('Commit 0123456');
    await expect(card.getByText('Preview failed', { exact: true })).toBeVisible();
    await expect(card.getByRole('link', { name: 'Open preview' })).toHaveCount(0);
    await expect(pane(page).getByRole('link', { name: 'Open preview' })).toHaveCount(0);
    await shot(page, info, `${name}-preview-failed`);

    // With the file screen available, the same commit opens its own preview address.
    await page.route('**/api/state*', async route => { await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ ...(await f.state()), files: 'https://overlord.test/f/fixture' }) }); });
    const ready = pane(page).locator('.report-card');
    await expect(ready.getByRole('link', { name: 'Open preview' })).toHaveAttribute('href', `https://overlord.test/f/fixture?commit=${commit}`);
    await expect(ready.getByText('Preview failed', { exact: true })).toHaveCount(0);

    // A reply recorded on the report shows on its card only, and the conversation keeps its one input.
    await f.apply('fixture-codex', { operation: 'comment', thread: withCommit, report: reportA, body: 'Looks right at this commit.' });
    await expect(ready.getByText('Looks right at this commit.')).toBeVisible();
    await expect(pane(page).locator('.report-card').getByText('Looks right at this commit.')).toHaveCount(1);
    await expect(pane(page).locator('section[aria-label="Conversation"]').getByText('Looks right at this commit.')).toHaveCount(0);
    await expect.poll(async () => (await f.state()).comments.find(c => c.body === 'Looks right at this commit.'), { timeout: 30000 }).not.toBeUndefined();
    const comment = (await f.state()).comments.find(c => c.body === 'Looks right at this commit.')!;
    expect(comment.report).toBe(reportA);
    expect(comment.report_commit).toBe(commit);
    await expect(pane(page).getByRole('textbox')).toHaveCount(1);
    await expect(pane(page).getByRole('textbox', { name: 'Message', exact: true })).toBeInViewport({ ratio: 1 });
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();

    // Without a commit there is no preview and no failure: no borrowed screen.
    await f.zoom(page, 'Report without a screen change');
    await page.locator(`article[data-thread="${withoutCommit}"]`).click();
    const plain = pane(page).locator('.report-card');
    await expect(plain).toContainText('Only words.');
    await expect(plain.getByText('No preview', { exact: true })).toBeVisible();
    await expect(plain.getByText('Preview failed', { exact: true })).toHaveCount(0);
    await expect(pane(page).getByRole('link', { name: 'Open preview' })).toHaveCount(0);
    await shot(page, info, `${name}-no-preview`);
    // A reply on a commit-less card still binds, with no commit copied.
    const plainReport = (await f.state()).journal.tasks.find(t => t.id === withoutCommit)!.reports[0].id;
    await f.apply('fixture-codex', { operation: 'comment', thread: withoutCommit, report: plainReport, body: 'Noted, no screen to check.' });
    await expect(plain.getByText('Noted, no screen to check.')).toBeVisible();
    await expect.poll(async () => (await f.state()).comments.find(c => c.body === 'Noted, no screen to check.'), { timeout: 30000 }).not.toBeUndefined();
    const plainComment = (await f.state()).comments.find(c => c.body === 'Noted, no screen to check.')!;
    expect(plainComment.report).toBe(plainReport);
    expect(plainComment.report_commit).toBeNull();

    // A reply written on the report by an earlier page and not sent shows above the one input, and still goes to its report.
    await f.keep('commander', 'kept-report-reply', 0, { operation: 'comment', thread: withoutCommit, report: plainReport, body: 'Written on a report.' });
    await page.reload();
    await expect(kept(page)).toContainText('Written on a report.');
    await pane(page).locator('button.send').click();
    await expect.poll(async () => (await f.state()).comments.find(c => c.body === 'Written on a report.')?.report).toBe(plainReport);
  });
});

test.describe('words left on a report by an earlier page', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test('stand in the one input of their conversation, and leave the first read small', async ({ page, fixture: f }) => {
    const thread = (await f.state()).threads[0].id, key = `ac.compose.thread.${thread}`;
    await page.evaluate(key => {
      localStorage.setItem(`${key}.report.one`, JSON.stringify({ body: '쓰다 만 답장', images: [] }));
      localStorage.setItem(`${key}.report.two`, JSON.stringify({ body: '', images: [], keeping: { id: 'never-arrived', body: '보내지 못한 답장', images: [] } }));
    }, key);
    const reads = recordState(page);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.getByRole('region', { name: 'Decisions waiting for you', exact: true })).toBeVisible();
    await page.waitForTimeout(1500);
    expect(new Set(reads.map(r => r.view))).toEqual(new Set(['first']));
    await page.goto(`${f.origin}/agent-company/other/${thread}`);
    await expect(message(page)).toHaveValue(/^(쓰다 만 답장\n보내지 못한 답장|보내지 못한 답장\n쓰다 만 답장)$/);
    expect(await page.evaluate(() => Object.keys(localStorage).filter(name => name.includes('.report.')))).toEqual([]);
    await page.reload();
    await expect(message(page)).toHaveValue(/쓰다 만 답장/);
    await expect(message(page)).toHaveValue(/보내지 못한 답장/);
  });
});
