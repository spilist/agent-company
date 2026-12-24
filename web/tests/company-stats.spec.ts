import { test, expect, type Page } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { mkdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { message, open, pane, started } from './comment-fixture.ts';
import { Fixture } from './workspace-fixture.ts';

const shots = resolve('../target/web-test-results');

async function openIndex(page: Page) {
	const close = page.getByRole('button', { name: 'Close conversation', exact: true });
	if (await close.isVisible()) await close.click();
	await page.getByRole('button', { name: 'Links', exact: true }).click();
	await page.getByText('Company index', { exact: true }).click();
	const index = page.getByRole('region', { name: 'Company index', exact: true });
	await expect(index).toBeVisible();
	return index;
}

async function buildFixture(page: Page) {
	const f = new Fixture();
	await f.start();
	await f.connect(page);
	await f.say(page);
	await f.enroll();
	mkdirSync(shots, { recursive: true });
	// A task that waited and then took a second worker: one waiting sortie, one without report, one gap.
	const waiting = (await f.apply('fixture-codex', { operation: 'open', title: 'Company stats wait demo', body: 'Wait then resume.', requirements: 'Show the wait gap.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
	const first = await f.apply('fixture-codex', { operation: 'take', task: waiting, expected: (await f.thread(waiting)).basis.task!.expected });
	await f.apply('fixture-codex', { operation: 'wait', task: waiting, expected: (await f.thread(waiting)).basis.task!.expected, sortie: first.result.key, reason: 'Need a main answer.', resume_when: 'Main replies.', uncertain: false, commit: null });
	await f.apply('commander', { operation: 'revise', task: waiting, expected: (await f.thread(waiting)).basis.task!.expected, title: 'Company stats wait demo', requirements: 'Show the wait gap.', consumer: 'commander', reason: 'Resume after the answer.' });
	await f.apply('fixture-codex', { operation: 'take', task: waiting, expected: (await f.thread(waiting)).basis.task!.expected });
	// Free text alone never establishes partial completion.
	const partial = (await f.apply('fixture-codex', { operation: 'open', title: 'Company stats partial demo', body: 'Partial report.', requirements: 'Show the partial marker.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
	const taken = await f.apply('fixture-codex', { operation: 'take', task: partial, expected: (await f.thread(partial)).basis.task!.expected });
	await f.apply('fixture-codex', { operation: 'report', task: partial, expected: (await f.thread(partial)).basis.task!.expected, sortie: taken.result.key, summary: '모든 부분을 마쳤습니다.', evidence: [{ reference: 'browser fixture', observation: 'Partial result.' }], commit: null });
	return { f, waiting, partial };
}

test('company index shows journal statistics and distinguishes recent from stale timings', async ({ browser }) => {
	const context = await browser.newContext({ viewport: { width: 390, height: 664 } });
	const page = await context.newPage();
	const { f, waiting, partial } = await buildFixture(page);
	try {
		mkdirSync(join(f.store, 'evidence'), { recursive: true });
		const timings = (age: number) => {
			const at = Math.floor(Date.now() / 1000) - age;
			return writeFile(join(f.store, 'evidence/perf-series.jsonl'), [
				{ rev: '0123456789', at: at - 3600, ms: 150 },
				{ rev: '89abcdef12', at, ms: 310, build: { threads: 0, comments: 0, proposals: 0, wall_us: {}, thread_cpu_us: {}, confirmation: { pairs: [], fastest_ratio: 2, reproduced: true, load_1: null, cpus: null } }, local_ms: 92000, ci: { pr: 1, run: 1234, queue_seconds: 0, run_seconds: 419 } },
			].map(row => JSON.stringify(row)).join('\n'));
		};
		await timings(60);
		const views: string[] = [];
		page.on('request', request => { if (request.url().endsWith('/api/state')) views.push(request.headers()['ac-view'] ?? ''); });
		await page.goto(f.origin + '/agent-company/');
		const index = await openIndex(page);
		const table = index.getByRole('table', { name: 'Recent installs' });
		await expect(index.getByRole('heading').first()).toHaveText('State build');
		await expect(index).toContainText('Regression · 2.07×');
		await expect(table.locator('tbody code')).toHaveText(['89abcde', '0123456']);
		await expect(table.locator('td')).toHaveText(['310.0', '1m 32s', '0s', '6m 59s', '150.0', '—', '—', '—']);
		await expect(table.getByRole('link')).toHaveAttribute('href', 'https://github.com/spilist/agent-company/actions/runs/1234');
		await expect(index).toContainText('Workers per task');
		await expect(index).toContainText('2 tasks · 3 workers · 1 reported · 1 waiting · 0 uncertain · 1 without report · 0 wasted · partial completion unknown · 1 waits with a next worker');
		// The fixture's wait ends when the task is made ready and the next worker takes it: one resumed wait,
		// no question was asked, so nobody is named, and main is never credited without a record.
		await expect(index).not.toContainText('Waiting for main');
		await expect(index.getByRole('heading', { name: 'Waits, last 7 days', exact: true })).toBeVisible();
		await expect(index).toContainText(/1 resumed · \d+s · 0 still open · 0 ended without a worker · 0s/);
		await expect(index).toContainText(/On the commander 0s · on main 0s · released, awaiting the next start \d+s · no record says who \d+s/);
		const waits = index.locator('details.task').filter({ hasText: '1 wait, longest first, times in UTC' });
		await waits.locator('summary').click();
		await expect(waits.locator('.item')).toContainText(waiting);
		await expect(waits.locator('.item')).toContainText('next worker');
		// Links reads the statistics again by themselves, so a quiet store still moves them with the clock.
		expect(views).toContain('stats');
		await expect(index).toContainText('no token record');
		await expect(index).toContainText('CI per pull request');
		await expect(index).toContainText('Code growth');
		await expect(index).toContainText('Daily retrospective');
		await expect(index).toContainText('Prompts');
		await expect(index).toContainText('member');
		await expect(index).toContainText('Automatic devices');
		await expect(index).toContainText('ac workspace watch');
		// Opening a report cannot turn an unrecorded outcome into a count.
		const link = page.getByRole('link', { name: 'Company stats partial demo', exact: true });
		await index.locator('details.task').filter({ has: link }).locator('summary .muted').click();
		await expect(index).not.toContainText('partial 1/1');
		// The same stored facts work on a narrow display. Resize and move
		// the clock input before checking the independent stale case.
		const overflow = () => index.evaluate(node => node.scrollWidth - node.clientWidth);
		expect(await overflow()).toBeLessThanOrEqual(0);
		await page.setViewportSize({ width: 1280, height: 800 });
		await timings(3 * 86400);
		await page.goto(f.origin + '/agent-company/?links');
		await page.getByText('Company index', { exact: true }).click();
		await expect(index).toContainText('stale 89abcdef12');
		expect(await overflow()).toBeLessThanOrEqual(0);
		await index.locator('details.task').filter({ has: link }).locator('summary .muted').click();
		await link.press('Enter');
		await expect(page).toHaveURL(new RegExp('/' + partial + '$'));
		await expect(page.getByRole('button', { name: 'Close conversation', exact: true })).toBeVisible();
		await context.close();
	} finally { await f.close(); }
});

test('Links keeps its statistics through an unchanged answer and draws the next one', async ({ page }) => {
	const { f } = await buildFixture(page);
	try {
		const board = (await f.state()).stats!;
		const week = board.week!;
		const at = (offset: number) => new Date(Date.parse(week.to) + offset).toISOString();
		let answer = { ...board, week: { ...week, to: at(-60000), resumed: { count: 9, seconds: 9 } } };
		let unchanged = 0;
		await page.clock.install();
		await page.route('**/api/state', route => {
			const headers = route.request().headers();
			if (headers['ac-view'] !== 'stats') return route.continue();
			const etag = `"${answer.week!.to}"`;
			if (headers['if-none-match'] === etag) { unchanged++; return route.fulfill({ status: 304, headers: { etag } }); }
			return route.fulfill({ json: { stats: answer }, headers: { etag } });
		});
		await page.goto(f.origin + '/agent-company/');
		const index = await openIndex(page);
		await expect(index).toContainText('9 resumed · 9s');
		await page.clock.runFor(3000);
		await expect.poll(() => unchanged).toBeGreaterThan(0);
		await expect(index).toContainText('9 resumed · 9s');
		answer = { ...board, week: { ...week, to: at(3600000), resumed: { count: 7, seconds: 7 } } };
		await page.clock.runFor(3000);
		await expect(index).toContainText('7 resumed · 7s');
		await expect(index).toContainText(`to ${at(3600000).slice(0, 16).replace('T', ' ')} UTC`);
	} finally { await f.close(); }
});

test('Links says when its statistics could not be read again, until a read succeeds', async ({ page }) => {
	const { f } = await buildFixture(page);
	try {
		let failing = false;
		await page.route('**/api/state', route => failing && route.request().headers()['ac-view'] === 'stats' ? route.abort() : route.continue());
		await page.goto(f.origin + '/agent-company/');
		const index = await openIndex(page), old = page.locator('[data-notice="links-stats-stale"]');
		await expect(index).toContainText('Waits, last 7 days');
		await expect(old).toHaveCount(0);
		failing = true;
		await expect(old).toHaveText('Statistics could not be read again · showing the last ones', { timeout: 15000 });
		failing = false;
		await expect(old).toHaveCount(0);
	} finally { await f.close(); }
});

test('Links keeps its headings and says that the first statistics are loading or could not be read', async ({ page }) => {
	const { f } = await buildFixture(page);
	let release = () => {};
	try {
		let answer = 'hold';
		const held = new Promise<void>(done => { release = done; });
		await page.clock.install();
		await page.route('**/api/state', async route => {
			if (route.request().headers()['ac-view'] !== 'stats') return route.continue();
			if (answer === 'hold') { await held; return route.abort(); }
			return answer === 'fail' ? route.abort() : route.continue();
		});
		await page.goto(f.origin + '/agent-company/');
		const index = await openIndex(page), wait = index.locator('[data-stats-wait]'), failed = page.locator('[data-notice="links-stats-stale"]');
		const headings = async () => { for (const name of ['Workers per task', 'Waits, last 7 days', 'Tokens']) await expect(index.getByRole('heading', { name, exact: true })).toBeVisible(); };
		await expect(wait).toHaveText('Loading worker and wait statistics…');
		await headings();
		await expect(index).toContainText('The journal has no token record per worker session.');
		answer = 'fail'; release();
		await expect(failed).toHaveText('Worker and wait statistics could not be read. Trying again.');
		await expect(wait).toHaveCount(0);
		await headings();
		answer = 'pass';
		await page.clock.runFor(3000);
		await expect(index).toContainText('still open');
		await expect(failed).toHaveCount(0);
		await headings();
	} finally { release(); await f.close(); }
});

test.use({ locale: 'ko-KR' });

test('Links puts the latest publication in the first viewport and remembers verified reading', async ({ page, browser }) => {
	test.setTimeout(90000);
	const { f, waiting } = await buildFixture(page);
	try {
		const root = f.origin + '/agent-company/';
		const links = page.getByRole('button', { name: 'Links' });
		const list = page.getByRole('region', { name: 'Recently published' });
		await page.goto(root);
		await page.getByRole('button', { name: 'Home', exact: true }).click();
		await links.click();
		await expect(list).toContainText('No pages published yet.');
		const thread = (await f.state()).comments[0].thread;
		const prose = 'A readable paragraph. '.repeat(180);
		const markdown = [
			'Follow **one command** through the system.', '## Design', prose,
			'## Operations', '```mermaid\nflowchart TD\nA --> B --> C --> D\n```', prose,
			'### Recovery', '```mermaid\nflowchart LR\nX --> Y\n```', prose,
			'## Conclusion', prose, '## Notes', '## References', '## Appendix'
		].join('\n\n');
		const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis, title: 'Architecture', markdown, critique: { required: 0, reason: 'Routine fixture', exception: null } });
		const id = (await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest })).key;
		await f.apply('fixture-codex', { operation: 'question', thread: waiting, basis: (await f.thread(waiting)).basis, body: 'Next step?', options: [], respondent: 'commander', affects: [], supersedes: null });
		const state = await f.state();
		const article = state.wiki.publications[0];
		const wiki = state.links.find(link => link.group === 'Wiki')!;
		for (let i = 1; i <= 5; i++) {
			const title = 'Earlier ' + i;
			const resolved_at = i === 5 ? article.resolved_at : '2020-01-0' + i + 'T10:00:00Z';
			const archived = [
				{ status: 'File missing · unverified', observation: 'missing', html: null },
				{ status: 'Historical · coverage unknown', basis: null },
				{ status: 'In progress · Outdated · input or evidence changed', progress: true }
			][i - 1];
			state.wiki.publications.push({ ...article, id: 'older-' + i, title, resolved_at, current: !archived, progress: false, ...archived });
			state.links.push({ ...wiki, title, page: '?wiki=older-' + i });
		}
		state.wiki.publications.push({ ...article, id: 'superseded', head: false, title: 'Superseded' });
		state.files = 'https://files.example.org/';
		await page.route('**/api/state', route => route.fulfill({ json: state }));
		const first = list.getByRole('link').first();
		for (const width of [390, 1280]) {
			await page.setViewportSize({ width, height: 640 });
			await page.goto(root);
			await page.getByRole('button', { name: 'Home', exact: true }).click();
			await expect(page.locator('main .waiting').first()).toBeVisible();
			await expect(page.locator('main [data-decision]')).toBeVisible();
			await page.evaluate(() => { window.scrollTo(0, 600); document.querySelector('main')!.scrollTop = 600; });
			await links.click();
			await expect(first).toBeInViewport({ ratio: 1 });
			await expect(first).toHaveAccessibleName('Architecture');
			await expect(first).toContainText('Follow one command through the system.');
			await expect(first.locator('time')).toHaveAttribute('datetime', article.resolved_at!);
			await expect(first).toContainText('Unread');
			await expect(list.getByRole('link')).toHaveCount(1);
			await list.getByText('Earlier publications').click();
			await expect(list.getByRole('link').nth(1)).toHaveAccessibleName('Earlier 5');
			await expect(list.getByRole('link').nth(2).locator('time')).toHaveText(/^Jan [45], 2020/);
			await list.getByText('Archive', { exact: true }).click();
			await expect(list.getByRole('link').nth(3).locator('.meta span')).toHaveText('Outdated');
			await expect(list.getByRole('link').nth(4).locator('.meta span')).toHaveText('Historical');
			await expect(list.getByRole('link').last()).toContainText('Unavailable');
			await expect(list.getByText(/Unread/)).toHaveCount(1);
			await expect(list.getByRole('link')).toHaveCount(6);
			const tree = page.getByRole('navigation', { name: 'Reading' });
			await expect(tree.locator(':scope > details > summary')).toHaveText(['Wiki', 'Documents']);
			await tree.getByText('Wiki', { exact: true }).click();
			await expect(list).toBeHidden();
			await tree.getByText('Wiki', { exact: true }).click();
			await tree.getByText('Documents', { exact: true }).click();
			await expect(tree.getByText('ac / docs', { exact: true })).toBeVisible();
			await expect(tree.getByRole('link', { name: 'Decisions.md', exact: true })).toHaveAttribute('href', '/agent-company/?read=file&repo=ac&path=docs%2FDecisions.md');
		}
		const matching = { ...article };
		Object.assign(article, { observation: 'different', current: false, status: 'File different · unverified', html: null });
		// A wiki row opens in place with the board the list shows, so wait until the list has read the change.
		const changed = list.getByRole('link', { name: 'Architecture' });
		await expect(changed).toContainText('Verified text unavailable');
		await changed.click();
		await expect(page.locator('.publication')).toContainText('no longer matches');
		await page.goBack();
		await expect(first).toHaveAccessibleName('Earlier 5');
		// Back from an article keeps the lists the reader had open: the archive and the documents.
		await expect(page.getByRole('navigation', { name: 'Reading' }).getByText('ac / docs', { exact: true })).toBeVisible();
		const unavailable = list.getByRole('link', { name: 'Architecture' });
		await expect(unavailable).not.toContainText('Unread');
		await expect(unavailable).toContainText('Verified text unavailable');
		Object.assign(article, matching);
		await page.reload();
		await expect(first).toHaveAccessibleName('Architecture');
		await expect(first).toContainText('Unread');
		await page.unroute('**/api/state');
		const endpoint = root + 'api/wiki/' + id + '/read';
		const headers = { Authorization: 'Bearer ' + f.token };
		const mark = (digest: string) => page.request.put(endpoint, { headers, data: { digest } });
		expect((await mark('wrong')).status()).toBe(409);
		const phone = await browser.newPage({ viewport: { width: 390, height: 844 } });
		await f.connect(phone);
		await phone.goto(root + '?links');
		const latest = phone.getByRole('link', { name: 'Architecture', exact: true });
		await expect(latest.locator('b')).toHaveText('Unread');
		await page.route(endpoint, route => route.abort(), { times: 1 });
		await first.click();
		await expect(page.locator('.publication .markdown')).toContainText('one command');
		await page.goBack();
		await expect(first.locator('b')).toHaveText('Unread');
		const recorded = page.waitForResponse(endpoint);
		await first.click();
		await expect(page).toHaveURL(root + '?wiki=' + id);
		await expect(page.locator('.publication .markdown')).toContainText('one command');
		expect((await recorded).ok()).toBeTruthy();
		await expect(latest).not.toContainText('Unread');
		await expect(latest).toBeVisible();
		await phone.close();
		expect((await mark(article.digest)).ok()).toBeTruthy();
		const worker = readFileSync(join(f.store, 'credentials/fixture-codex.key'), 'utf8').trim();
		const workerView = await page.request.get(root + 'api/state', { headers: { Authorization: 'Bearer ' + worker } });
		expect((await workerView.json()).read_publications).toEqual([]);
		const back = page.getByRole('link', { name: '← Links' });
		const contents = page.getByRole('navigation', { name: 'Contents' });
		const toggle = contents.getByRole('button', { name: /Contents/ });
		const target = page.getByRole('heading', { name: 'Recovery' });
		const recovery = contents.getByRole('button', { name: 'Recovery', exact: true });
		await expect(back).toBeVisible();
		await expect(toggle).toBeHidden();
		await contents.getByText('Operations').click();
		await recovery.click();
		await expect(target).toBeInViewport({ ratio: 1 });
		await expect(recovery).toHaveAttribute('aria-current', 'location');
		// A version change reloads the reader while diagrams on both sides of this heading are settling.
		const diagrams = page.locator('.markdown .wiki-diagram img');
		await expect(diagrams).toHaveCount(2);
		await recovery.click();
		const line = (await target.boundingBox())!.y;
		const outline = (await contents.boundingBox())!;
		const below = (await diagrams.last().boundingBox())!;
		expect(below.y).toBeGreaterThan(line);
		expect(below.y + below.height).toBeLessThan(outline.y + outline.height);
		let change = true;
		await page.route('**/_app/version.json', route => change
			? route.fulfill({ json: { version: 'a'.repeat(40) } })
			: route.continue());
		const reload = page.waitForEvent('load');
		page.once('framenavigated', () => change = false);
		await page.evaluate(() => window.dispatchEvent(new Event('online')));
		await reload;
		await expect(diagrams).toHaveCount(2);
		await expect.poll(async () => (await target.boundingBox())!.y).toBeCloseTo(line, 0);
		// A late resize below the visible heading must not anchor the prose to the side column.
		await diagrams.last().evaluate(async image => {
			image.style.height = image.getBoundingClientRect().height + 80 + 'px';
			await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
		});
		expect((await target.boundingBox())!.y).toBeCloseTo(line, 0);
		await expect(recovery).toHaveAttribute('aria-current', 'location');
		await expect(back).toBeVisible();
		await page.goBack();
		await expect(first).toBeVisible();
		await expect(first).not.toContainText('Unread');
		await page.goForward();
		await page.reload();
		await expect(back).toBeVisible();
		await page.setViewportSize({ width: 390, height: 844 });
		await expect(toggle).toHaveAttribute('aria-expanded', 'false');
		await toggle.click();
		await expect(contents.locator('#sections')).not.toHaveCSS('box-shadow', 'none');
		await recovery.click();
		await expect(toggle).toHaveAttribute('aria-expanded', 'false');
		await expect(toggle).toContainText('Recovery');
		expect((await target.boundingBox())!.y).toBeGreaterThanOrEqual((await toggle.boundingBox())!.y + (await toggle.boundingBox())!.height);
		await page.getByRole('heading', { name: 'Conclusion' }).evaluate(h => h.scrollIntoView());
		await expect(toggle).toContainText('Conclusion');
		await back.click();
		await expect(first).toBeInViewport();
		await expect(first).not.toContainText('Unread');
		await page.goto(root + '?wiki=older-5');
		await expect(back).toHaveAttribute('href', '/agent-company/?links');
		await page.goto(root);
		await page.getByRole('button', { name: 'Home', exact: true }).click();
		await links.click();
		// On a phone the first screen opens Links once the full board has arrived; stop only after that.
		await expect(first).toHaveAccessibleName('Architecture');
		await f.stop();
		await f.restart();
		await page.reload();
		await expect(first).toHaveAccessibleName('Architecture');
		await expect(first).not.toContainText('Unread');
	} finally { await f.close(); }
});

test('reader history keeps each passage through links, delayed files and browser traversal', async ({ page }) => {
	test.setTimeout(90000);
	const f = new Fixture();
	try {
		await f.start();
		await f.connect(page);
		const thread = await f.say(page, 'Collect the operating notes.');
		await f.enroll();
		const publish = async (thread: string, title: string, markdown: string) => {
			const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis, title, markdown, critique: { required: 0, reason: 'Routine fixture', exception: null } });
			return (await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest })).key as string;
		};
		const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Record the alternate route.' })).result.thread;
		const archived = await publish(other, 'Related notes', 'Earlier instructions.');
		await f.apply('fixture-codex', { operation: 'comment', thread: other, body: 'Revise the earlier instructions.' });
		const second = await publish(other, 'Related notes', 'Read the operating notes alongside the decision.');
		const earlierPath = (await f.state()).wiki.publications.find(p => p.id === archived)!.path;
		const prose = 'A paragraph about the project.\n\n'.repeat(30);
		const id = await publish(thread, 'Operating notes', [
			'## Start', '```mermaid\nflowchart TD\nA --> B\n```', prose, '## Middle', 'See Related notes here.',
			'`' + earlierPath + '`', '[prior edition](?wiki=' + archived + ')', 'Core Operating Principles', '`docs/Decisions.md`', '[pinned](https://github.com/spilist/agent-company/blob/abc123/docs/Decisions.md)',
			'[foreign](https://example.com/docs/Decisions.md)', '[missing](docs/Missing.md)', '[explicit](?wiki=' + second + ')',
			'```\nRelated notes\n```', prose
		].join('\n\n'));
		const root = f.origin + '/agent-company/';
		const back = page.getByRole('button', { name: 'Back', exact: true });
		const forward = page.getByRole('button', { name: 'Forward', exact: true });
		const link = (name: string) => page.getByRole('link', { name, exact: true }).first();
		const passage = link('Related notes');
		const y = () => passage.evaluate(el => el.getBoundingClientRect().top);
		const diagram = page.locator('.wiki-diagram img');
		for (const width of [390, 1280]) {
			await page.setViewportSize({ width, height: 844 });
			await page.goto(root + '?wiki=' + id);
			await expect(diagram).toHaveCount(1);
			await expect(passage).toHaveAttribute('href', '/agent-company/?wiki=' + second);
			await expect(link('prior edition')).toHaveAttribute('href', '/agent-company/?wiki=' + archived);
			await link(earlierPath).click();
			await expect(page).toHaveURL(root + '?wiki=' + archived);
			await expect(page.locator('.markdown')).toHaveText('Earlier instructions.');
			await back.click();
			await expect(diagram).toHaveCount(1);
			await expect(page.locator('pre a')).toHaveCount(0);
			await expect(link('foreign')).toHaveAttribute('href', 'https://example.com/docs/Decisions.md');
			await expect(link('explicit')).toHaveAttribute('href', '/agent-company/?wiki=' + second);
			await passage.evaluate(el => el.scrollIntoView({ block: 'center' }));
			const before = await y();
			await passage.click();
			await expect(page).toHaveURL(root + '?wiki=' + second);
			await page.getByRole('region', { name: 'Linked from' }).getByRole('link', { name: 'Operating notes' }).click();
			await expect(diagram).toHaveCount(1);
			await expect(page.locator('h1')).toBeInViewport();
			await page.goBack();
			await expect(page.locator('h1')).toHaveText('Related notes');
			await back.click();
			await expect(diagram).toHaveCount(1);
			await expect.poll(y).toBeCloseTo(before, 0);
			await forward.click();
			await expect(page.locator('h1')).toHaveText('Related notes');
			await page.goForward();
			await expect(page.locator('h1')).toBeInViewport();
			await link('Conversation').click();
			await expect(page.locator('.reader .prose').first()).toHaveText('Collect the operating notes.');
			await back.click();
			await expect(diagram).toHaveCount(1);
			await link('Core Operating Principles').click();
			await expect(page.locator('.markdown')).toContainText('Judge by consumer outcomes');
			await back.click();
			await link('pinned').click();
			await expect(link('Cited version on GitHub ↗')).toHaveAttribute('href', /blob\/abc123\/docs\/Decisions.md/);
			await link('State ownership').click();
			await expect(page.locator('h1')).toHaveText('State Ownership');
			await back.click();
			await expect(link('State ownership')).toBeInViewport();
			await link('State ownership').evaluate(el => { el.scrollIntoView({ block: 'start' }); el.closest('main')!.scrollTop -= 130; });
			const spot = () => link('State ownership').evaluate(el => el.getBoundingClientRect().top), held = await spot();
			await link('State ownership').click();
			await expect(page.locator('h1')).toHaveText('State Ownership');
			await link('intake review').click();
			await expect(page.getByRole('heading', { name: 'Conversation intake', exact: true })).toBeInViewport();
			await back.click();
			await expect(page.locator('h1')).toHaveText('State Ownership');
			const gate = Promise.withResolvers<void>();
			await page.route('**/api/repo-file?*', async route => { await gate.promise; await route.fulfill({ status: 404 }); }, { times: 1 });
			await back.click();
			await page.getByText('Loading…', { exact: true }).waitFor();
			await back.click();
			await expect(diagram).toHaveCount(1);
			gate.resolve();
			await forward.click();
			await expect.poll(spot).toBeCloseTo(held, 0);
			await back.click();
			await expect(diagram).toHaveCount(1);
			await link('missing').click();
			await expect(page.getByRole('alert')).toContainText('Unable to read');
			await back.click();
			const pending = Promise.withResolvers<void>();
			const started = Promise.withResolvers<void>();
			await page.route('**/api/repo-file?*', async route => {
				started.resolve();
				await pending.promise;
				await route.fulfill({ json: { text: 'Late result' } });
			}, { times: 1 });
			await link('docs/Decisions.md').click();
			await started.promise;
			await back.click();
			pending.resolve();
			await expect(diagram).toHaveCount(1);
			await expect(page.locator('h1')).toHaveText('Operating notes');
			await expect(page.locator('.reader')).not.toContainText('Late result');
			expect(await page.evaluate(() => document.querySelector('main')!.scrollWidth)).toBe(width);
		}
		const snapshot = await f.state();
		const article = snapshot.wiki.publications.find(p => p.id === second)!;
		snapshot.wiki.publications.push({ ...article, title: 'Core Operating Principles', id: 'conflict' });
		await page.route('**/api/state', route => route.fulfill({ json: snapshot }));
		await page.goto(root + '?wiki=' + id);
		await expect(page.getByText('Core Operating Principles', { exact: true })).toBeVisible();
		await expect(link('Core Operating Principles')).toHaveCount(0);
		await expect(link('docs/Decisions.md')).toBeVisible();
	} finally { await f.close(); }
});

test('root paths and relative links stay in the checkout being read', async ({ page }) => {
	const f = new Fixture();
	try {
		await f.start();
		const docs = join(f.directory, 'overlord', 'docs');
		mkdirSync(join(docs, 'design', 'reviews'), { recursive: true });
		await writeFile(join(docs, 'design', 'Guide.md'), '`./reviews/Reader History.md`');
		await writeFile(join(docs, 'design', 'reviews', 'Reader History.md'), 'The passage stays in view.');
		await writeFile(join(docs, 'Install.md'), 'Second checkout instructions.');
		await writeFile(join(docs, 'Panes.md'), '`docs/Install.md` and docs/Install.md and [relative](../docs/Install.md)');
		await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Second checkout' });
		await f.connect(page);
		await page.goto(f.origin + '/agent-company/?read=file&repo=overlord&path=docs%2FPanes.md');
		const references = page.locator('.markdown a');
		await expect(references).toHaveCount(3, { timeout: 3000 });
		for (const reference of await references.all()) {
			await expect(reference).toHaveAttribute('href', '/agent-company/?read=file&repo=overlord&path=docs%2FInstall.md');
		}
		await references.first().click();
		await expect(page.locator('.markdown')).toHaveText('Second checkout instructions.');
		await page.goto(f.origin + '/agent-company/?read=file&repo=overlord&path=docs%2Fdesign%2FGuide.md');
		await page.getByRole('link', { name: './reviews/Reader History.md' }).click();
		await expect(page.locator('.markdown')).toHaveText('The passage stays in view.');
		await expect(page.locator('.reader .status')).toHaveText('Checkout · overlord / docs/design/reviews/Reader History.md');
	} finally { await f.close(); }
});

test('whole inline code references respect collisions, checkout access and reading history', async ({ page }) => {
	const f = new Fixture();
	try {
		await f.start();
		await f.connect(page);
		const thread = await f.say(page, 'Review the reading list.');
		await f.enroll();
		const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis,
			title: 'Reading list', markdown: '`Decisions` and `./docs/Decisions.md:2–4` and `Decisions / Review` and `docs/Install.md` and `.private/Secret.md` and `./.private/Secret.md` and `web/Workspace.md` and `X/Runbook.md`',
			critique: { required: 0, reason: 'Routine fixture', exception: null } });
		const id = (await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest })).key;
		const state = await f.state();
		const article = state.wiki.publications[0];
		for (const other of ['one', 'two']) state.wiki.publications.push({ ...article, id: other, title: 'Decisions / Review', html: '<p>Draft</p>' });
		state.repositories.push({ ...state.repositories[0], slug: 'second' });
		state.links.push({ group: 'Documents', repository: 'second', path: '/second/docs/Install.md', board: null, page: null, title: 'Install', text: '' });
		await page.route('**/api/state', route => route.fulfill({ json: state }));
		const url = f.origin + '/agent-company/?wiki=' + id;
		await page.goto(url);
		const code = page.locator('.markdown code');
		await expect(code.locator('a')).toHaveText(['Decisions', './docs/Decisions.md:2–4', 'web/Workspace.md']);
		for (const index of [0, 1]) {
			await code.nth(index).getByRole('link').click();
			await expect(page.getByRole('article', { name: 'Repository document' })).toContainText('Checkout · ac / docs/Decisions.md');
			await expect(page.locator('.markdown')).toContainText('State ownership');
			await expect(page.getByRole('region', { name: 'Linked from' }).getByRole('link', { name: 'Reading list' })).toHaveAttribute('href', '/agent-company/?wiki=' + id);
			await expect(page.getByRole('link', { name: '← Links' })).toHaveAttribute('href', '/agent-company/?links');
			await page.getByRole('button', { name: 'Back', exact: true }).click();
			await expect(page).toHaveURL(url);
		}
		state.actor = 'fixture-codex';
		await page.reload();
		await expect(code).toHaveCount(8);
		await expect(code.locator('a')).toHaveCount(0);
	} finally { await f.close(); }
});

test.describe('Browser timings', () => {
	test.use({ locale: 'en-US', viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

	async function frames(page: Page) {
		await page.evaluate(() => new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
	}

	async function index(page: Page) {
		return (await openIndex(page)).getByRole('region', { name: 'Browser timings' });
	}

	test('foreground board and edit estimates include delayed work and survive a visit', async ({ page }, info) => {
		test.setTimeout(60000);
		const f = await started(page);
		try {
			await expect(await index(page)).toContainText('First view · 0 samples');
			const reads: string[] = [];
			let delay = 0;
			await page.route('**/api/state', async route => {
				const view = route.request().headers()['ac-view'];
				// The open index's own stats clock may still read once before the visit leaves it.
				if (view !== 'stats') reads.push(view);
				if (view === 'first' && delay) await new Promise(done => setTimeout(done, delay));
				await route.continue();
			});
			const root = f.origin + '/agent-company/';
			for (delay of [0, 800]) {
				await page.goto(root);
				await expect(page.locator('.first-read button')).toBeEnabled();
				await frames(page);
				expect([...new Set(reads)]).toEqual(['first']);
			}
			await f.whole(page);
			await f.zoom(page);
			await open(page, 'Alpha plan');
			const field = message(page);
			await field.press('a');
			await frames(page);
			await field.evaluate(el => el.addEventListener('input', () => requestAnimationFrame(() => {
				const until = performance.now() + 300;
				while (performance.now() < until) { /* Occupy the input task. */ }
			}), { once: true }));
			await field.press('b');
			await frames(page);
			await field.tap();
			const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
			await field.evaluate(el => {
				const editor = el as HTMLTextAreaElement;
				const original = editor.setRangeText;
				editor.setRangeText = new Proxy(original, { apply(target, receiver, args) {
					const until = performance.now() + 200;
					while (performance.now() < until) { /* Delay virtual preview. */ }
					editor.setRangeText = original;
					return Reflect.apply(target, receiver, args);
				} });
			});
			await keyboard.getByRole('button', { name: 'h', exact: true }).tap();
			await frames(page);
			await keyboard.getByRole('button', { name: /^Shift ·/ }).tap();
			await frames(page);
			await expect(field).toHaveValue('abh');
			await pane(page).getByRole('button', { name: 'Hide keyboard' }).tap();
			const panel = await index(page);
			await expect(panel).toContainText('First view · 2 samples');
			await expect(panel).toContainText('Comment edit · 3 samples');
			await panel.screenshot({ path: info.outputPath('timings.png') });
			await page.goto(root + '?links');
			await page.getByText('Company index', { exact: true }).click();
			await expect(panel).toContainText('Comment edit · 3 samples');
			const stored = await page.evaluate(() => JSON.parse(localStorage.getItem('ac.timings.commander')!));
			const { board, comment } = stored;
			expect(board).toHaveLength(2);
			expect(board[1][1]).toBeGreaterThanOrEqual(800);
			expect(comment[1][1]).toBeGreaterThanOrEqual(300);
			expect(comment[2][1]).toBeGreaterThanOrEqual(200);
			expect(Object.keys(stored)).toEqual(['board', 'comment']);
			for (const row of [...board, ...comment]) expect(row).toEqual([expect.any(Number), expect.any(Number)]);
			await expect(panel).toContainText(board.map((row: number[]) => row[1]).join(' → ') + ' ms');
			await expect(panel).toContainText(comment.map((row: number[]) => row[1]).join(' → ') + ' ms');

			await page.getByRole('button', { name: 'Home', exact: true }).click();
			await f.whole(page);
			await f.zoom(page);
			await open(page, 'Alpha plan');
			await page.evaluate(() => {
				const set = Storage.prototype.setItem;
				Storage.prototype.setItem = function(key, value) {
					if (key.startsWith('ac.timings.')) throw new Error('Unavailable');
					set.call(this, key, value);
				};
			});
			for (const deferred of [true, false]) {
				await field.evaluate((el, later) => {
					const interrupt = () => {
						Object.defineProperty(document, 'hidden', { configurable: true, value: true });
						document.dispatchEvent(new Event('visibilitychange'));
						Reflect.deleteProperty(document, 'hidden');
						document.dispatchEvent(new Event('visibilitychange'));
					};
					el.addEventListener('input', () => later ? requestAnimationFrame(interrupt) : interrupt(), { once: true });
				}, deferred);
				await field.press('a');
				await frames(page);
			}
			await field.press('c');
			await frames(page);
			await page.evaluate(() => window.dispatchEvent(new PageTransitionEvent('pagehide')));
			await index(page);
			await expect(panel).toContainText('Storage unavailable');
			await expect(panel).toContainText('Background interval excluded');
			await expect(panel).toContainText('Comment edit · 4 samples');
		} finally { await f.close(); }
	});

	test('only a bounded numerical batch survives disconnect and another account starts empty', async ({ page, context }) => {
		const f = await started(page);
		try {
			await page.evaluate(() => {
				const now = Date.now();
				localStorage.setItem('ac.timings.commander', JSON.stringify({
					board: [[now - 6 * 86400000, 777]], comment: Array.from({ length: 22 }, () => [now, 123]),
				}));
			});
			await page.reload();
			await open(page, 'Alpha plan');
			await page.evaluate(() => {
				const later = Date.now() + 2 * 86400000;
				Date.now = () => later;
				const set = Storage.prototype.setItem;
				Storage.prototype.setItem = function(key, value) {
					if (key.startsWith('ac.timings.')) document.body.dataset.writes = String(Number(document.body.dataset.writes ?? 0) + 1);
					set.call(this, key, value);
				};
			});
			const field = message(page);
			const peer = await context.newPage();
			await peer.goto(f.origin + '/agent-company/_app/version.json');
			await peer.evaluate(() => localStorage.setItem('ac.timings.commander', JSON.stringify({ board: [[Date.now() - 6 * 86400000, 777], [Date.now(), 778]], comment: Array.from({ length: 18 }, () => [Date.now(), 456]) })));
			await field.press('a');
			await frames(page);
			await page.evaluate(() => window.dispatchEvent(new PageTransitionEvent('pagehide')));
			for (const key of ['b', 'c']) { await field.press(key); await frames(page); }
			await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
			await page.getByRole('button', { name: 'Settings', exact: true }).click();
			await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
			await expect(page.locator('body')).toHaveAttribute('data-writes', '2');
			const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('ac.timings.commander')!));
			expect(saved.comment).toHaveLength(20);
			expect(saved.comment.slice(0, 17).map((row: number[]) => row[1])).toEqual(Array(17).fill(456));
			expect(saved.board.map((row: number[]) => row[1])).toEqual([778]);
			await page.getByLabel('Access key', { exact: true }).fill(readFileSync(join(f.store, 'credentials/fixture-claude.key'), 'utf8').trim());
			await page.getByRole('button', { name: 'Connect', exact: true }).click();
			const panel = await index(page);
			await expect(panel).toContainText('Comment edit · 0 samples');
		} finally { await f.close(); }
	});
});

test('commander sees a budget warning, its trend and recovery on a phone', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 } });
  const page = await context.newPage();
  const f = new Fixture();
  await f.start();
  let level = 'attention';
  const reads: string[] = [];
  await page.route('**/api/response-performance', route => { reads.push('status'); return route.fulfill({ json: { level, stale: false } }); });
  await page.route('**/api/response-performance/trend', route => { reads.push('trend'); return route.fulfill({ json: {
    level, stale: false,
    trend: [{ at: 1797672600, view: 'board', encoding: 'identity', build_ms: 900, first_ms: 900, raw_bytes: 9000000, encoded_bytes: 9000000 }, { at: 1797672676, view: 'first', encoding: 'gzip', build_ms: 400, first_ms: 420, raw_bytes: 2000000, encoded_bytes: 1100000 }],
  } }); });
  try {
    await page.clock.install();
    await f.connect(page);
    const summary = page.locator('summary', { hasText: 'Board speed' });
    await expect(summary).toHaveText(/Over its limit$/);
    await expect(summary).toBeVisible();
    expect(reads).not.toContain('trend');
    await summary.click();
    await expect(page.getByRole('row', { name: /Phone 420 ms 400 ms 1\.10 MB$/ })).toBeVisible();
    expect(reads.filter(read => read === 'trend')).toHaveLength(1);
    expect(await page.locator('main.workspace').evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
    await expect(page.locator('td.over')).toHaveText(['420 ms', '1.10 MB']);
    for (const [next, said] of [['unknown', 'Not measured enough yet'], ['ok', '']]) {
      level = next!;
      await page.clock.fastForward(30000);
      if (said) { await expect(summary).toHaveText(new RegExp(`${said}$`)); await expect(summary).toBeVisible(); } else await expect(summary).toHaveCount(0);
    }
  } finally { await context.close(); await f.close(); }
});
