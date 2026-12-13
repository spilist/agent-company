import { test, expect } from '@playwright/test';
import { resolve } from 'node:path';
import type { Thread, Workspace } from '../src/workspace.ts';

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
  await expect(pane.locator('.review-status')).toHaveText(`Review: unknown · no credited review for ${head.slice(0, 7)}`);
  // Each server status reads as one line, with no summary repeated.
  for (const [status, line] of [['pass', 'Review: pass · review-head-a'], ['overruled', 'Review: block overruled · review-head-a'], ['blocked', `Review: blocked · ${head.slice(0, 7)}`]] as const) {
    data.wiki.report_reviews = [{ task: 'work', report: 'report', status, receipt: status === 'blocked' ? null : 'review-head-a' }];
    await page.reload();
    await page.locator('article[data-thread="work"] .note-content').click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation' }).locator('.review-status')).toHaveText(line);
  }
  // Knowledge names the commit each review read and its receipt, and marks a head the latest report no longer names.
  data.wiki.proposals[0]!.reviews[0]!.receipt = 'review-head-a';
  data.wiki.proposals[0]!.reviews.push({ ...data.wiki.proposals[0]!.reviews[0]!, id: 'older', context: 'older', commit: 'b'.repeat(40), receipt: 'review-head-b' });
  await page.reload();
  await page.locator('article[data-thread="work"] .note-content').click();
  const pane2 = page.getByRole('complementary', { name: 'Selected conversation' });
  await pane2.getByRole('button', { name: 'Knowledge', exact: true }).click();
  await pane2.locator('details.proposal > summary').click();
  const summaries = pane2.locator('details.proposal details > summary');
  await expect(summaries.nth(0)).toHaveText(`intent · delivered pass · complete · available · for ${head.slice(0, 7)}`);
  await expect(summaries.nth(1)).toHaveText('intent · delivered pass · complete · available · for bbbbbbb · not the reported head');
  await summaries.nth(1).click();
  await expect(pane2.getByText('receipt review-head-b')).toBeVisible();
});
