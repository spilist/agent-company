import { test as base, expect } from '@playwright/test';
import { kept, message, pane, shot, sizes, started, turned } from './comment-fixture.ts';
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

  test('a report card previews its own commit or fails visibly, and replies on it bind to that report', async ({ page, fixture: f }, info) => {
    test.setTimeout(60000);
    await f.enroll();
    // A report with a commit, and a report without one: each card draws only its own state.
    const withCommit = (await f.apply('fixture-codex', { operation: 'open', title: 'Report with a screen change', body: 'Report with a screen change.', requirements: 'Show the screen.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
    const takeA = await f.apply('fixture-codex', { operation: 'take', task: withCommit, expected: (await f.thread(withCommit)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: withCommit, expected: (await f.thread(withCommit)).basis.task!.expected, sortie: takeA.result.key, summary: 'Changed the screen.', evidence: [{ reference: 'browser fixture', observation: 'Screen changed.' }], commit });
    const withoutCommit = (await f.apply('fixture-codex', { operation: 'open', title: 'Report without a screen change', body: 'Report without a screen change.', requirements: 'Show the words.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
    const takeB = await f.apply('fixture-codex', { operation: 'take', task: withoutCommit, expected: (await f.thread(withoutCommit)).basis.task!.expected });
    await f.apply('fixture-codex', { operation: 'report', task: withoutCommit, expected: (await f.thread(withoutCommit)).basis.task!.expected, sortie: takeB.result.key, summary: 'Only words. ' + 'A real summary runs to several sentences. '.repeat(24), evidence: [{ reference: 'browser fixture', observation: 'No screen change.' }], commit: null });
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

    // A reply on the card binds to that report and shows on the card only.
    const turn = (card: typeof ready) => card.getByRole('button', { name: /^Reply on this report…/ });
    const reply = pane(page).getByRole('textbox', { name: 'Your reply on the report', exact: true });
    await turned(page);
    await turn(ready).tap();
    await expect(reply).toHaveAccessibleDescription(/^Replying on the report: /);
    await reply.tap();
    await expect(reply).toBeFocused();
    await expect(page.locator('.vkb-bottom')).toHaveCount(1);
    expect(await page.locator('.vkb-bottom').evaluate(el => Math.round(innerHeight - el.getBoundingClientRect().bottom))).toBe(8);
    await expect(page.locator('.vkb-bottom')).toBeInViewport({ ratio: 1 });
    await reply.fill('Looks right at this commit.');
    await pane(page).getByRole('button', { name: 'Send reply', exact: true }).click();
    await expect(ready.getByText('Looks right at this commit.')).toBeVisible();
    await expect(pane(page).locator('.report-card').getByText('Looks right at this commit.')).toHaveCount(1);
    await expect(pane(page).locator('section[aria-label="Conversation"]').getByText('Looks right at this commit.')).toHaveCount(0);
    await expect.poll(async () => (await f.state()).comments.find(c => c.body === 'Looks right at this commit.'), { timeout: 30000 }).not.toBeUndefined();
    const comment = (await f.state()).comments.find(c => c.body === 'Looks right at this commit.')!;
    expect(comment.report).toBe(reportA);
    expect(comment.report_commit).toBe(commit);
    await expect(pane(page).getByRole('textbox')).toHaveCount(1);
    await expect(reply).toHaveValue('');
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
    await turned(page);
    await turn(plain).tap();
    await reply.fill('Noted, no screen to check.');
    await pane(page).getByRole('button', { name: 'Send reply', exact: true }).click();
    await expect(plain.getByText('Noted, no screen to check.')).toBeVisible();
    await expect.poll(async () => (await f.state()).comments.find(c => c.body === 'Noted, no screen to check.'), { timeout: 30000 }).not.toBeUndefined();
    const plainComment = (await f.state()).comments.find(c => c.body === 'Noted, no screen to check.')!;
    expect(plainComment.report).toBe(plainReport);
    expect(plainComment.report_commit).toBeNull();

    // A reply written on the report by an earlier page and not sent shows above the one input, and still goes to its report.
    await f.keep('commander', 'kept-report-reply', 0, { operation: 'comment', thread: withoutCommit, report: plainReport, body: 'Written on a report.' });
    await page.reload();
    await expect(kept(page)).toContainText('Written on a report.');
    await expect(kept(page)).toContainText('Reply on a report');
    expect((await kept(page).locator('.state').boundingBox())!.height, 'a long summary leaves the words in sight').toBeLessThanOrEqual(48);
    await turned(page);
    await pane(page).locator('button.send').click();
    await expect.poll(async () => (await f.state()).comments.find(c => c.body === 'Written on a report.')?.report).toBe(plainReport);
  });
});

test.describe('words left on a report by an earlier page', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test('stay with their own report, apart from Message, and leave the first read small', async ({ page, fixture: f }) => {
    await f.enroll();
    const thread = (await f.apply('fixture-codex', { operation: 'open', title: 'Redo the header', body: 'Redo the header.', requirements: 'Show it.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
    const expected = async () => (await f.thread(thread)).basis.task!.expected;
    const sortie = (await f.apply('fixture-codex', { operation: 'take', task: thread, expected: await expected() })).result.key;
    const id = (await f.apply('fixture-codex', { operation: 'report', task: thread, expected: await expected(), sortie, summary: 'The header is done.', evidence: [{ reference: 'fixture', observation: 'Observed.' }], commit: null })).result.key as string;
    const key = `ac.compose.thread.${thread}`;
    await page.evaluate(([key, id]) => {
      localStorage.setItem(`${key}.report.${id}`, JSON.stringify({ body: '쓰다 만 답장', images: [], keeping: { id: 'never-arrived', body: '보내지 못한 답장', images: [] } }));
    }, [key, id]);
    const reads = recordState(page);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.getByRole('region', { name: 'Decisions waiting for you', exact: true })).toBeVisible();
    await page.waitForTimeout(1500);
    expect(new Set(reads.map(r => r.view))).toEqual(new Set(['first']));
    await page.goto(`${f.origin}/agent-company/other/${thread}`);
    await expect(message(page)).toHaveValue('');
    const left = pane(page).getByRole('button', { name: 'Reply on a report · not sent yet', exact: true });
    await expect(left).toHaveAccessibleDescription('The header is done.');
    await expect(pane(page).getByRole('button', { name: 'Reply on this report… · not sent yet', exact: true })).toBeVisible();
    await turned(page);
    await left.tap();
    const reply = pane(page).getByRole('textbox', { name: 'Your reply on the report', exact: true });
    await expect(reply).toHaveValue('보내지 못한 답장\n쓰다 만 답장');
    await turned(page);
    await page.reload();
    await expect(reply).toHaveValue('보내지 못한 답장\n쓰다 만 답장');
    await turned(page);
    await pane(page).getByRole('button', { name: 'Send reply', exact: true }).tap();
    await expect.poll(async () => (await f.state()).comments.find(c => c.body === '보내지 못한 답장\n쓰다 만 답장')?.report).toBe(id);
    await expect(reply).toHaveValue('');
    await pane(page).getByRole('button', { name: 'Write a message', exact: true }).tap();
    await expect(message(page)).toHaveValue('');
    await expect(pane(page).getByRole('button', { name: /not sent yet/ })).toHaveCount(0);
  });
});
