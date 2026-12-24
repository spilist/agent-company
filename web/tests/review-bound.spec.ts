import { test, expect } from '@playwright/test';
import { resolve } from 'node:path';
import { reviewLine, type Comment, type Thread, type Workspace } from '../src/workspace.ts';
import { shot } from './comment-fixture.ts';

const head = 'a'.repeat(40);
const basis = { context_revision: 1, coverage: { count: 1, digest: 'source', last_message: 'request' }, previous: null, task: null, mission_revision: null };

function fixture(): Workspace {
  const thread: Thread = { id: 'work', target: { kind: 'task', id: 'work' }, revision: 1, generation: 1, session: 'owner', route_role: null, coverage: basis.coverage, basis, status: { state: 'work', label: 'Needs consumer assessment', needs_me: false, also_needs_me: false }, interpretation: null };
  return {
    schema: 'ac.workspace.v3', actor: 'owner', waiting: [{ kind: 'work', mission: 'goal', task: 'work', thread: 'work', session: 'consumer', phase: 'reported', title: 'Work', standing: 'Awaiting judgement' }], sessions: [], grants: [], commissions: [], questions: [], decisions: [], interpretations: [], frames: [], threads: [thread],
    goals: [{ mission: 'goal', repository: 'ac', title: 'Goal', closed: false, met: 0, dropped: 0, untouched: false, work: [{ task: 'work', repository: 'ac', title: 'Work', judge: 'consumer', phase: 'reported', label: 'Needs consumer assessment', standing: 'Awaiting judgement', undecided: false, conditions: [{ text: 'Work', square: 'unmet' }] }] }],
    links: [], repositories: [{ slug: 'ac', remote: null, actor: 'upgrade', reason: 'Home', recorded_at: '2026-12-09T00:00:00.000Z', checkout: true, areas: [] }],
    boards: { no_area: { goals: 1, threads: 1 }, list: [{ key: 'mission:goal', kind: 'goal', repository: 'ac', title: 'Goal', threads: ['work'], goals: [], readings: [] }, { key: 'other', kind: 'other', repository: null, title: 'Everything else', threads: [], goals: [], readings: [] }] },
    comments: [], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] }, delivery: { attempts: [], receivers: [], pending: [] },
    wip: { max_open_goals: 5, open_goals: 1, full: false }, retro: { time_kst: '09:00', period_hours: 24, latest: null },
    journal: {
      schema: 'ac.journal.v1', store: 'test-only', observed_at: '2026-12-09T00:00:00.000Z',
      missions: [{ id: 'goal', revisions: [] }],
      tasks: [{
        id: 'work', mission: 'goal', state: { phase: 'reported', revision: 2, generation: 2 }, current_sortie: 'sortie', latest_report: 'report', reference: null,
        revisions: [{ revision: 2, mission_revision: 1, title: 'Work', requirements: 'Retain the observed result.', consumer: 'consumer', authority: 'Test data only', reason: 'Test', actor: 'owner', recorded_at: '2026-12-09T00:00:00.000Z' }],
        sorties: [{ id: 'sortie', owner: 'owner', basis: { mission_revision: 1, revision: 2, generation: 2 }, recorded_at: '2026-12-09T00:00:00.000Z' }],
        reports: [{ id: 'report', sortie: 'sortie', basis: { mission_revision: 1, revision: 2, generation: 2 }, actor: 'owner', outcome: 'delivered', summary: 'Observed the installed caller.', resume_when: null, evidence: [], recorded_at: '2026-12-09T00:00:00.000Z', commit: head }],
        assessments: [],
      }],
    },
  } as Workspace;
}

// The card draws the status the server computed for the report's own commit and decides
// nothing itself: no computed status is unknown, whatever reviews the client could see.
test('report card shows one-line review status for its own commit', async ({ page }) => {
  const data = fixture();
  data.wiki.proposals = [{
    id: 'proposal', thread: 'work', basis: basis as never, critique: null, author_context: 'author', actor: 'owner',
    title: 'Conclusion', content: 'conclusion', digest: 'digest', recorded_at: '2026-12-09T00:00:00.000Z', progress: false,
    current: true, review_ready: false, status: 'Needs review', critique_status: '', html: '<p>conclusion</p>',
    reviews: [{
      id: 'review', proposal: 'proposal', recorder: 'owner', provenance: 'test', context: 'fresh', lens: 'intent',
      verdict: 'pass', complete: true, available: true, unread: 'none', evidence: [{ reference: 'fixture', observation: 'Read head.' }],
      findings: [], dispositions: [], disposition_history: [], commit: head, receipt: null,
    }],
  }] as never;
  await page.route('https://workspace.test/agent-company/**', async route => {
    const path = new URL(route.request().url()).pathname.slice('/agent-company/'.length);
    if (path === 'api/state') await route.fulfill({ json: data });
    else if (path === 'api/identity') await route.fulfill({ status: 404 });
    else if (path.startsWith('api/')) await route.fulfill({ status: 405 });
    else await route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') ? path : 'index.html') });
  });
  await page.goto('https://workspace.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('read-only-browser-test');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByRole('region', { name: 'ac repository', exact: true }).getByRole('link', { name: 'ac', exact: true }).click();
  await page.locator('[data-board="mission:goal"]').getByRole('link', { name: 'Goal', exact: true }).click();
  await expect(page.locator('[data-board="mission:goal"]')).toBeVisible();
  const card = page.locator('article[data-thread="work"]');
  await card.locator('.note-content').click();
  const pane = page.getByRole('complementary', { name: 'Selected conversation' });
  await expect(pane.locator('.review-status')).toHaveText(`Review: not loaded · ${head.slice(0, 7)}`);
  data.wiki.report_reviews = [{ task: 'work', report: 'report', status: 'pass', receipt: 'review-head-a' }];
  await page.reload();
  await card.locator('.note-content').click();
  await expect(pane.locator('.review-status')).toHaveText('Review: pass · review-head-a');
  // Knowledge names the commit each review read and its receipt, and marks a head the latest report no longer names.
  data.wiki.proposals[0]!.reviews![0]!.receipt = 'review-head-a';
  data.wiki.proposals[0]!.reviews!.push({ ...data.wiki.proposals[0]!.reviews![0]!, id: 'older', context: 'older', commit: 'b'.repeat(40), receipt: 'review-head-b' });
  data.wiki.proposals.push({ ...data.wiki.proposals[0]!, id: 'adopted' });
  data.wiki.publications = [{ id: 'article', thread: 'work', proposal: 'adopted', title: 'Published', head: true, current: true, observation: 'matching', html: '<p>Published text</p>', state: 'published', decisions: [],
    status: 'Published', basis, authority: null, path: 'article.md', digest: 'digest', publisher: 'owner', prepared_at: '2026-12-09T00:00:00.000Z', progress: false, resolved_at: null, problem: null }];
  for (const known of [true, false]) {
    if (!known) data.journal.tasks[0]!.reports[0]!.commit = null;
    await page.goto('https://workspace.test/agent-company/ac/mission:goal/work?conversation');
    const knowledge = page.getByRole('complementary', { name: 'Selected conversation' });
    await knowledge.getByRole('button', { name: 'Knowledge', exact: true }).click();
    const draft = knowledge.locator('details.proposal');
    const article = knowledge.locator('details').filter({ has: page.getByText('Adoption evidence', { exact: true }) });
    for (const section of [draft, article]) {
      await section.locator(':scope > summary').click();
      const summaries = section.locator('details > summary');
      const unknown = ' · reported head unknown';
      const label = 'intent · delivered pass · complete · available · for ';
      await expect(summaries.nth(0)).toHaveText(label + 'aaaaaaa' + (known ? '' : unknown));
      await expect(summaries.nth(1)).toHaveText(label + 'bbbbbbb' + (known ? ' · not the reported head' : unknown));
      await summaries.nth(1).click();
      await expect(section.getByText('receipt review-head-b')).toBeVisible();
    }
  }
});

test('review text draws the server status only for the matching report', () => {
  const data = fixture();
  const report = data.journal.tasks[0]!.reports[0]!;
  for (const [status, line] of [['pass', 'Review: pass · review-head-a'], ['overruled', 'Review: block overruled · review-head-a'], ['blocked', `Review: blocked · ${head.slice(0, 7)}`], ['unknown', `Review: unknown · no credited review for ${head.slice(0, 7)}`]] as const) {
    data.wiki.report_reviews = [{ task: 'work', report: report.id, status, receipt: status === 'blocked' || status === 'unknown' ? null : 'review-head-a' }];
    expect(reviewLine(data, report)).toBe(line);
  }
  expect(reviewLine(data, { ...report, id: 'different' })).toBe(`Review: not loaded · ${head.slice(0, 7)}`);
  expect(reviewLine(data, { ...report, commit: null })).toBe('Review: unknown · no commit');
});

// Landing review records in both wire shapes. #376 sends `landing_review` true (written as main)
// or false; #382 sends it only as true and adds `main_at_write`. Other comments carry neither.
const said = (sequence: number, actor: string, body: string, more: Partial<Comment> = {}): Comment => ({
  sequence, id: `comment-${sequence}`, thread: 'work', actor, body, recorded_at: `2026-12-09T00:${String(sequence).padStart(2, '0')}:00.000Z`,
  source: { session: 'ac.workspace', event: `comment-${sequence}`, snapshot: `digest-${sequence}` },
  acknowledged_by: [], images: [], report: null, report_commit: null, mark: 'covered', ...more,
});
const reference = 'https://github.com/owner/repository/pull/9#issuecomment-41';
const pixel = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=';
const receipt = { reference, observation: `Reviewed head: ${head}, Base: ${'b'.repeat(40)}, review SHA256 ${'c'.repeat(64)}, discussion SHA256 ${'d'.repeat(64)}` };

test('landing review records fold apart from replies and say nothing in previews', async ({ page }, info) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const data = fixture();
  data.comment_cursors = {};
  data.comments = [
    said(1, 'owner', 'Looks right at this commit.', { report: 'report', report_commit: head }),
    said(2, 'owner', JSON.stringify({ review: receipt, verdict: 'pass' }), { report: 'report', report_commit: head, landing_review: true, main_at_write: true, images: [{ id: 'record-image', mime: 'image/png', size: 68 }], amended: { id: 'amend-2', at: '2026-12-09T00:06:00.000Z', digest: 'amended-2', original: 'first draft of the decision' } }),
    // Stored before this field existed, in the automatic record's words: still an ordinary message.
    said(3, 'owner', '보고 report의 독립 검토 (pass): written before records were marked'),
    said(4, 'owner', JSON.stringify({ review: receipt, verdict: 'blocker' }), { report: 'report', report_commit: head, landing_review: false }),
    said(5, 'owner', '보고 report의 독립 검토 (unknown): no Independent review for this head', { landing_review: true }),
  ];
  const titles = ['Ordinary title', '{"verdict":"unmarked"}'];
  const openings = titles.map((body, i) => ({ thread: `main-${i}`, body }));
  for (const [i, title] of [...titles, ''].entries()) {
    const thread = `main-${i}`, base = data.threads[0]!;
    data.threads.push({ ...base, id: thread, target: { kind: 'main' }, status: { ...base.status, also_needs_me: true } });
    data.boards.list[1]!.threads.push(thread);
    data.comments.push(said(6 + i * 2, 'reviewer', 'Review only', { thread, landing_review: true }));
    if (title) data.comments.push(said(7 + i * 2, 'reviewer', title, { thread }));
  }
  data.recent = { said: [{ id: 'comment-3', thread: 'work', at: data.comments[2]!.recorded_at, about: 'Work', text: data.comments[2]!.body, work: [] }] };
  const record = data.comments[4]!;
  const original = record.body;
  const corrected = 'Corrected evidence — no Independent review for this head';
  const reads: string[] = [];
  await page.route('https://workspace.test/agent-company/**', async route => {
    const path = new URL(route.request().url()).pathname.slice('/agent-company/'.length);
    if (path === 'api/state') {
      const view = route.request().headers()['ac-view'] ?? 'full';
      reads.push(view);
      await route.fulfill({ json: view === 'first' ? { ...data, view, written: 0, comments: openings } : data });
    } else if (path === 'api/identity') await route.fulfill({ status: 404 });
    else if (path === 'api/commands') {
      const { key, command } = route.request().postDataJSON();
      expect(command).toEqual({ operation: 'amend', thread: 'work', comment: record.id, body: corrected, expected_digest: record.source.snapshot });
      record.body = command.body;
      record.amended = { id: key, at: record.recorded_at, digest: 'amended-5', original };
      await route.fulfill({ json: { key, actor: data.actor, result: { thread: 'work', comment: record.id, amendment: key } } });
    }
    else if (path === 'api/images/record-image') await route.fulfill({ contentType: 'image/png', body: Buffer.from(pixel, 'base64') });
    else if (path === 'api/find') await route.fulfill({ json: { matches: [] } });
    else if (path.startsWith('api/')) await route.fulfill({ status: 405 });
    else await route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') ? path : 'index.html') });
  });
  await page.goto('https://workspace.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('read-only-browser-test');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const checkTitles = async () => {
    for (const [i, title] of [...titles, 'Main role'].entries()) {
      await expect(page.locator(`[data-also="main-${i}"] span`)).toHaveText(title);
    }
  };
  await checkTitles();
  await shot(page, info, 'p390-landing-first');
  expect([...new Set(reads)]).toEqual(['first']);
  await page.getByRole('button', { name: /goals and conversations/i }).click();
  await checkTitles();
  await page.getByRole('region', { name: 'ac repository', exact: true }).getByRole('link', { name: 'ac', exact: true }).click();
  await page.locator('[data-board="mission:goal"]').getByRole('link', { name: 'Goal', exact: true }).click();
  // The board note's last words skip the records and show the last ordinary message.
  const note = page.locator('article[data-thread="work"]');
  await expect(note).toContainText('written before records were marked');
  await expect(note).not.toContainText('no Independent review');
  await shot(page, info, `p390-landing-board`);
  await note.locator('.note-content').click();
  const pane = page.getByRole('complementary', { name: 'Selected conversation' });
  const card = pane.locator('.report-card');
  // The ordinary reply keeps its place; both records fold apart from it, and the Wiki review line is unchanged.
  await expect(card.locator('.reply')).toHaveCount(1);
  await expect(card.locator('.reply')).toContainText('Looks right at this commit.');
  await expect(card.locator('.review-status')).toHaveText(`Review: not loaded · ${head.slice(0, 7)}`);
  const records = card.locator('details.landing-record');
  await expect(records).toHaveCount(2);
  await expect(records.nth(0).locator('summary')).toHaveText(/^Landing review record · owner · written as main · .+ · Edited$/);
  // Without the write-time fact, as on a server before #382, no authorship is claimed either way.
  await expect(records.nth(1).locator('summary')).toHaveText(/^Landing review record · owner · [^·]+$/);
  // Folded, no conclusion shows; the summary carries no part of the body.
  for (const record of await records.all()) {
    await expect(record).not.toHaveAttribute('open');
    await expect(record.locator('pre').first()).toBeHidden();
    await expect(record.locator('summary')).not.toContainText(/pass|blocker|verdict/);
  }
  await shot(page, info, `p390-landing-folded`);
  await records.nth(0).locator('summary').click();
  await expect(records.nth(0)).toContainText('It is not install approval, the current merge state or a Wiki review.');
  // Exactly as written, with its attachment.
  await expect(records.nth(0).locator('pre').first()).toHaveText(data.comments[1]!.body);
  await expect(records.nth(0).locator('pre').first()).toContainText(reference);
  await expect(records.nth(0).getByRole('img', { name: 'Attached to this message' })).toBeVisible();
  await expect(records.nth(0).locator('pre').nth(1)).toHaveText('first draft of the decision');
  expect(await records.nth(0).evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  await records.nth(0).scrollIntoViewIfNeeded();
  await shot(page, info, `p390-landing-open`);
  // In the conversation the automatic record folds too, and the earlier unmarked message stays a message.
  const conversation = pane.getByRole('region', { name: 'Conversation', exact: true });
  await expect(conversation.locator('article.message')).toHaveCount(1);
  await expect(conversation.locator('article.message')).toContainText('written before records were marked');
  await expect(conversation.locator('details.landing-record')).toHaveCount(1);
  await expect(records.locator('.edit')).toHaveCount(0);
  const own = conversation.locator(`details[data-comment="${record.id}"]`);
  const summary = own.locator(':scope > summary');
  await expect(summary).not.toContainText('main');
  await expect(own.locator('pre')).toBeHidden();
  await summary.click();
  await expect(own.locator('pre')).toHaveText(original);
  await own.scrollIntoViewIfNeeded();
  await shot(page, info, `p390-landing-conversation`);
  const options = own.getByLabel('Message options');
  await options.click();
  await expect(own.locator('.source code')).toHaveText([record.id, record.source.snapshot]);
  await own.locator('.source').scrollIntoViewIfNeeded();
  for (const field of await own.locator('.source code').all()) await expect(field).toBeInViewport({ ratio: 1 });
  await shot(page, info, `p390-landing-source`);
  await page.setViewportSize({ width: 1280, height: 800 });
  expect(await records.nth(0).evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  await own.locator('.source').scrollIntoViewIfNeeded();
  for (const field of await own.locator('.source code').all()) await expect(field).toBeInViewport({ ratio: 1 });
  await shot(page, info, 'd1280-landing-source');
  await page.setViewportSize({ width: 390, height: 844 });
  await options.click();
  await own.getByRole('button', { name: 'Edit', exact: true }).click();
  const editor = own.getByLabel('Edit message', { exact: true });
  await expect(editor).toHaveValue(original);
  await editor.fill(corrected);
  await own.getByRole('button', { name: 'Save edit' }).click();
  await expect(own.locator('pre')).toHaveText([corrected, original]);
  await page.reload();
  await expect(own).not.toHaveAttribute('open');
  await summary.click();
  await expect(own.locator('pre')).toHaveText([corrected, original]);
  await expect(conversation.locator('article.message')).toHaveCount(1);
  await shot(page, info, `p390-landing-corrected`);
  const conversationUrl = page.url();
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  await page.getByRole('button', { name: 'Recent', exact: true }).click();
  await expect(page.locator('[data-recent="work"]')).toContainText('Work');
  await expect(page.locator('[data-recent="work"]')).toContainText('written before records were marked');
  await expect(page.locator('[data-recent="work"]')).not.toContainText('no Independent review');
  // Search does not expose a record as an ordinary excerpt, while old unmarked text stays searchable.
  const search = page.getByLabel('Find a conversation');
  await search.fill('no Independent review');
  await expect(page.getByRole('region', { name: 'Matching conversations' })).toContainText('Nothing matches.');
  await search.fill('written before records were marked');
  await expect(page.getByRole('region', { name: 'Matching conversations' })).toContainText('written before records were marked');
  // The reader shows the same conversation with the records folded.
  await page.goto('https://workspace.test/agent-company/?read=thread&id=work');
  const access = page.getByLabel('Access key', { exact: true });
  if (await access.isVisible()) { await access.fill('read-only-browser-test'); await page.getByRole('button', { name: 'Connect', exact: true }).click(); }
  await expect(page.locator('section[data-entry]')).toHaveCount(2);
  await expect(page.locator('details.landing-record')).toHaveCount(3);
  await expect(page.locator('details.landing-record pre').first()).toBeHidden();
  await page.locator('details.landing-record').first().locator('summary').click();
  await expect(page.locator('details.landing-record').first().getByRole('img', { name: 'Attached to this message' })).toBeVisible();
  await expect(page.locator('details.landing-record .edit')).toHaveCount(0);
  await shot(page, info, `p390-landing-reader`);
  data.actor = 'another';
  await page.goto(conversationUrl);
  await summary.click();
  await expect(own.locator('pre')).toHaveText([corrected, original]);
  await expect(own.locator('.edit')).toHaveCount(0);
});
