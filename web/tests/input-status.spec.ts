import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import type { DeliveryAttempt } from '../src/workspace.ts';

test('latest input updates on both surfaces and does not inherit another attempt or local receipt', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const threadId = await f.say(page, 'The original input');
    const snapshot = f.show();
    const thread = snapshot.threads.find(t => t.id === threadId)!;
    const message = snapshot.comments.find(c => c.thread === threadId)!;
    thread.session = 'fixture-codex';
    const attempt: DeliveryAttempt = { id: 'attempt', thread: threadId, session: thread.session, provider_session: 'test-fixture-codex', generation: thread.generation, messages: [{ id: message.id, digest: message.source.snapshot }], digest: 'digest', created_at: new Date().toISOString(), phase: 'submitted', current: true, messages_received: false, native_id: 'native', submitted_at: null, received_at: null, problem: null, recovery: null };
    await page.route('**/api/state', route => route.fulfill({ json: snapshot }));
    const note = page.locator(`[data-thread="${threadId}"]`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    const check = async (label: string) => { await expect(note.getByLabel('Latest input delivery')).toContainText(label); await expect(pane.getByLabel('Latest input delivery')).toContainText(label); };
    await check('Waiting to send');
    snapshot.delivery.attempts.push({ ...attempt, id: 'stale', generation: thread.generation + 1 });
    await check('Waiting to send');
    snapshot.delivery.attempts.push({ ...attempt, id: 'wrong-digest', messages: [{ id: message.id, digest: 'other' }] });
    await check('Waiting to send');
    snapshot.delivery.attempts.push(attempt);
    await check('Notification accepted; not yet read');
    attempt.phase = 'uncertain';
    await check('Delivery uncertain; inspect evidence');
    attempt.messages = [{ id: 'older', digest: 'older' }];
    snapshot.delivery.pending.push({ thread: threadId, session: thread.session!, count: 2, blocked_by: attempt.id });
    await check('Waiting behind an earlier uncertain delivery');
    attempt.phase = 'retryable';
    await check('Waiting behind an earlier delivery with a recovery conflict');
    snapshot.delivery.pending = [];
    await check('Delivery recovery conflict; inspect evidence');
    attempt.messages = [{ id: message.id, digest: message.source.snapshot }];
    await check('Delivery recovery conflict; inspect evidence');
    message.acknowledged_by.push('fixture-codex');
    await check('Read by fixture-codex');
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 1000 });
      const bounds = await note.getByLabel('Latest input delivery').evaluate(el => {
        const item = el.getBoundingClientRect(); const parent = el.closest('.note')!.getBoundingClientRect();
        return item.top >= parent.top && item.bottom <= parent.bottom && item.left >= parent.left && item.right <= parent.right;
      });
      expect(bounds).toBe(true);
    }
    await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('A new message with unknown receipt');
    await page.getByRole('button', { name: 'Send message', exact: true }).click();
    await check('Message receipt unknown');
    await expect(note.getByLabel('Latest input delivery')).toContainText('Last saved message: Read by fixture-codex');
    await page.reload();
    await check('Message receipt unknown');
  } finally { await f.close(); }
});

test('real controller delivery changes the visible message state without navigation', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'A real controller input');
    await f.enroll();
    const note = page.locator(`[data-thread="${thread}"]`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    const check = async (label: string) => { await expect(note.getByLabel('Latest input delivery')).toContainText(label); await expect(pane.getByLabel('Latest input delivery')).toContainText(label); };
    await check('Waiting to send');
    const poll = await f.deliver({ operation: 'poll', provider_session: 'test-fixture-codex', availability: 'idle', detail: 'Isolated browser fixture' });
    expect(poll.send).toBe(true);
    await check('Delivery uncertain; inspect evidence');
    await f.deliver({ operation: 'record', delivery: poll.delivery.id, outcome: { kind: 'accepted', submission: 'fixture-native' } });
    await check('Notification accepted; not yet read');
    await f.deliver({ operation: 'received', delivery: poll.delivery.id, digest: poll.delivery.digest });
    await check('Read by fixture-codex');
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'A separately posted reply' });
    await expect(pane.getByText('A separately posted reply')).toBeVisible();
    await check('Read by fixture-codex');
  } finally { await f.close(); }
});
