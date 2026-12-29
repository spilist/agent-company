import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test as base, expect } from '@playwright/test';
import { kept, message, pane, shot, sizes, started, turned } from './comment-fixture.ts';
import { echo, receiptTimeoutMs } from '../src/threads/compose.generated.ts';
import { Sender, type Here, type Outcome } from '../src/threads/sender.svelte.ts';
import { Fixture, recordState } from './workspace-fixture.ts';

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
    await expect(pane(page).getByText('Looks right at this commit.')).toHaveCount(1);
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
    const reads = await recordState(page);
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
    await pane(page).getByRole('button', { name: 'Switch to message', exact: true }).tap();
    await expect(message(page)).toHaveValue('');
    await expect(pane(page).getByRole('button', { name: /not sent yet/ })).toHaveCount(0);
  });
});

test.describe('the order of sending', () => {
  const test = base, f = new Fixture(), replaced = ['fetch', 'localStorage', '$state'] as const;
  const real = { fetch: globalThis.fetch, timeout: AbortSignal.timeout, own: replaced.map(name => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const) };
  let thread = '';
  const slot = (actor: string) => JSON.parse(localStorage.getItem(`ac.pending.actor.${actor}`) ?? 'null');
  const say = (body: string) => ({ operation: 'comment' as const, thread, body });

  function gate() {
    let open!: () => void;
    const wait = new Promise<void>(done => open = done);
    return { wait, open };
  }

  /** The class with a page that only reads the board, against the real server. `reply` sees each request once the server has answered it. */
  function page() {
    const trace: string[] = [], outcomes: Outcome[] = [];
    const here = { endpoint: `${f.origin}/agent-company/api`, written: '', token: f.token, epoch: 0, up: true, shown: null, board: null, first: false, thread: '' } as { -readonly [K in keyof Here]: Here[K] };
    const at: { reply(name: string): Promise<void>; leaving(name: string): void; act(outcome: Outcome): Promise<void> } = { reply: async () => {}, leaving: () => {}, act: async () => {} };
    globalThis.fetch = async (input, init) => {
      const name = `${init?.method ?? 'GET'} ${String(input).slice(here.endpoint.length + 1).replace(/\/.*/, '')}`;
      trace.push(name); at.leaving(name);
      const response = await real.fetch(input, init);
      await response.clone().arrayBuffer(); await at.reply(name);
      return response;
    };
    const read = async () => {
      const mark = sender.mark(), response = await fetch(`${here.endpoint}/state`, { headers: { Authorization: `Bearer ${here.token}` } });
      return { mark, board: await response.json(), stale: response.headers.get('AC-Stale') === '1' };
    };
    const draw = ({ mark, board, stale }: Awaited<ReturnType<typeof read>>) => {
      if (here.shown?.actor !== board.actor) { ++here.epoch; here.shown = here.board = board; sender.become(board.actor, true); }
      here.shown = here.board = board;
      return sender.take(board, mark, { stale, unchanged: false });
    };
    const refresh = async () => { draw(await read()); trace.push('drawn'); };
    const sender = new Sender(here, async outcome => { outcomes.push(outcome); await at.act(outcome); }, refresh);
    const become = async (actor: string) => { here.token = actor === 'commander' ? f.token : readFileSync(join(f.store, `credentials/${actor}.key`), 'utf8').trim(); await refresh(); };
    return { sender, here, at, trace, outcomes, read, draw, refresh, become, posts: () => trace.filter(name => name === 'POST commands').length };
  }
  async function recorded(body: string) {
    const watched = globalThis.fetch; globalThis.fetch = real.fetch;
    try { return (await f.state()).comments.filter(c => c.body === body).length; } finally { globalThis.fetch = watched; }
  }

  test.beforeAll(async () => {
    Object.assign(globalThis, { $state: Object.assign(<T>(value: T) => value, { snapshot: structuredClone }) });
    const kept = new Map<string, string>();
    const storage = { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => { kept.set(key, value); Object.assign(storage, { [key]: value }); }, removeItem: (key: string) => { kept.delete(key); Reflect.deleteProperty(storage, key); } };
    Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: storage });
    await f.start();
  });
  test.beforeEach(async () => {
    await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Plan ${++f.serial}`, session: 'fixture-codex' });
    thread = (await f.state()).threads.at(-1)!.id;
  });
  test.afterEach(() => { globalThis.fetch = real.fetch; AbortSignal.timeout = real.timeout; for (const key of Object.keys(localStorage)) if (key.startsWith('ac.')) localStorage.removeItem(key); });
  test.afterAll(async () => {
    for (const [name, own] of real.own) if (own) Object.defineProperty(globalThis, name, own); else Reflect.deleteProperty(globalThis, name);
    await f.close();
  });

  test('a request is saved before it leaves and a lost receipt is settled by the same request, recorded once', async () => {
    const { sender, at, outcomes, refresh, posts } = page(), body = 'Receipt lost', left: unknown[] = [];
    await refresh();
    at.leaving = name => { if (name === 'POST commands') left.push(slot('commander')?.input); };
    at.reply = async name => { if (name === 'POST commands' && posts() === 1) throw new TypeError('The connection was lost.'); };
    expect(await sender.send(say(body))).toBe(false);
    expect(await recorded(body)).toBe(1);
    expect(outcomes).toContainEqual({ kind: 'problem', detail: 'The connection was lost.', unconfirmed: true });
    expect(left[0]).toMatchObject({ command: { body } });
    expect(slot('commander').input).toEqual(left[0]);
    expect(await sender.send(say('Another message'))).toBe(false);
    expect(posts()).toBe(1);
    expect(await sender.retry()).toBe(true);
    expect(left).toEqual([left[0], left[0]]);
    expect(await recorded(body)).toBe(1);
    expect([sender.pending, slot('commander')]).toEqual([null, null]);
  });

  test('a receipt that does not come within its time leaves the request saved', async () => {
    const { sender, refresh } = page(), waits: number[] = [];
    await refresh();
    AbortSignal.timeout = ms => { waits.push(ms); return AbortSignal.abort(new DOMException('The operation timed out.', 'TimeoutError')); };
    expect(await sender.send(say('Never answered'))).toBe(false);
    expect(waits).toEqual([receiptTimeoutMs]);
    expect(slot('commander')).toMatchObject({ input: { command: { body: 'Never answered' } } });
    expect(sender.unsettled?.input.key).toBe(slot('commander').input.key);
  });

  test('nothing else leaves until the board that shows the message is drawn', async () => {
    const { sender, at, refresh, posts, trace } = page(), read = gate(), reading = gate();
    await refresh();
    at.reply = async name => { if (name === 'GET state' && posts()) { reading.open(); await read.wait; } };
    const sent = sender.send(say('First'));
    await reading.wait;
    expect(sender.busy).toBe(true);
    expect(await sender.send(say('Second'))).toBe(false);
    read.open();
    expect(await sent).toBe(true);
    expect(sender.busy).toBe(false);
    expect(posts()).toBe(1);
    expect(trace.slice(-3)).toEqual(['POST commands', 'GET state', 'drawn']);
  });

  test('messages with the same words leave one at a time, each after the page has taken the one before', async () => {
    const { sender, at, refresh, trace } = page(), body = 'Same words';
    await refresh();
    for (const id of ['one', 'two']) expect(await sender.write(say(body), `${thread}-${id}`)).toBe(true);
    trace.length = 0;
    const [saved, sending, queued] = [echo(false, true, false, false, false), echo(false, false, true, true, false), echo(false, false, false, false, false)], shown: string[][] = [];
    at.reply = async name => { if (name === 'POST commands') shown.push(sender.outgoing.map(row => row.label)); };
    at.act = async outcome => { if (outcome.kind === 'accepted') { await new Promise(done => setTimeout(done, 20)); trace.push('taken'); shown.push(sender.outgoing.map(row => row.label)); } };
    await sender.sendAll();
    const each = ['POST commands', 'taken', 'GET state', 'drawn'];
    expect(trace).toEqual([...each, ...each]);
    expect(shown).toEqual([[sending, queued], [saved, queued], [sending], [saved]]);
    expect(await recorded(body)).toBe(2);
    expect([sender.drafts, sender.outgoing, sender.pending]).toEqual([[], [], null]);
  });

  test('a late receipt for one identity changes nothing of the next', async () => {
    const { sender, at, refresh, become, outcomes, here } = page(), late = gate(), arrived = gate();
    await refresh();
    at.reply = async name => { if (name === 'POST commands') { arrived.open(); await late.wait; } };
    const sent = sender.send(say('From the first'));
    await arrived.wait;
    const other = { actor: 'fixture-codex', input: { key: 'other', command: say('From the second') } };
    localStorage.setItem('ac.pending.actor.fixture-codex', JSON.stringify(other));
    await become('fixture-codex');
    const epoch = here.epoch;
    late.open(); await sent;
    expect(outcomes).toContainEqual(expect.objectContaining({ kind: 'accepted', current: false }));
    expect([slot('fixture-codex'), sender.pending, here.epoch]).toEqual([other, other, epoch]);
    expect(await recorded('From the first')).toBe(1);
  });

  for (const by of ['Write', 'Send']) test(`changing identity while ${by} is keeping a draft sends nothing and loses nothing`, async () => {
    const { sender, at, refresh, become, posts } = page(), held = gate(), arrived = gate();
    await refresh();
    at.reply = async name => { if (name === 'PUT drafts') { arrived.open(); await held.wait; } };
    const write = () => sender.write(say('Only its author may send this'), undefined, by === 'Send');
    const kept = by === 'Write' ? write() : Promise.resolve(false), all = sender.sendAll(by === 'Send' ? write : undefined);
    await arrived.wait; await become('fixture-codex'); held.open();
    expect(await kept).toBe(false); await all;
    expect([posts(), sender.drafts.length, sender.sending]).toEqual([0, 0, false]);
    await become('commander');
    expect(sender.drafts.map(item => item.command.body)).toEqual(['Only its author may send this']);
    expect(await sender.remove(sender.drafts[0]!.id)).toBe(true);
  });

  test('a board read before a draft was kept or a message was recorded takes neither away', async () => {
    const { sender, read, draw, refresh, at } = page(), body = 'Kept while the board was read';
    await refresh();
    const beforeDraft = await read();
    expect(await sender.write(say(body), `${thread}-kept`)).toBe(true);
    expect(draw(beforeDraft)).toEqual({ again: true, tagged: false });
    expect(sender.drafts.map(item => item.command.body)).toEqual([body]);
    const beforeSend = await read();
    at.act = async outcome => { if (outcome.kind === 'accepted') { draw(beforeSend); expect(slot('commander')).toMatchObject({ committed: true }); expect(sender.outgoing.map(row => row.id)).toEqual([`${thread}-kept`]); } };
    await sender.sendAll();
    expect([sender.pending, slot('commander'), sender.outgoing]).toEqual([null, null, []]);
    expect(await recorded(body)).toBe(1);
  });
});
