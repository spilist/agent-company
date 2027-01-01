import { test, expect, type Page } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { message, open, pane, started } from './comment-fixture.ts';
import { Fixture, recordState, checkoutFile, expectLockedFiles, expectRefusal, linuxFiles, refusedFile, serveFiles } from './workspace-fixture.ts';
import { workspaceAccessKey, type Workspace } from '../src/page/workspace.ts';
import type { HomeBlock } from '../src/board/board.ts';
import type { Machine } from '../src/worker/readiness.ts';

async function rewrite(page: Page, change: (data: Workspace) => void) {
	await page.route('**/api/state', async route => {
		const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '', 'ac-base': '' } }), data = await response.json();
		change(data);
		await route.fulfill({ response, json: data, headers: { ...response.headers(), etag: '' } });
	});
}

async function publish(f: Fixture, thread: string, title: string, markdown: string) {
	const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis, title, markdown, critique: { required: 0, reason: 'Routine fixture', exception: null } });
	return (await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest })).key as string;
}
test('Links on a phone says whether the last install slowed the board and whether each periodic job ran', async ({ page }) => {
	const f = new Fixture();
	await f.start();
	try {
		await page.setViewportSize({ width: 390, height: 844 });
		await f.connect(page);
		mkdirSync(join(f.store, 'evidence'), { recursive: true });
		const installs = (age: number) => {
			const at = Math.floor(Date.now() / 1000) - age;
			return writeFile(join(f.store, 'evidence/perf-series.jsonl'), [
				{ rev: '0123456789', at: at - 3600, ms: 150 },
				{ rev: '89abcdef12', at, ms: 310, build: { threads: 0, comments: 0, proposals: 0, wall_us: {}, thread_cpu_us: {}, confirmation: { pairs: [], fastest_ratio: 2, reproduced: true, load_1: null, cpus: null } }, local_ms: 92000, ci: { pr: 1, run: 1234, queue_seconds: 0, run_seconds: 419 } },
			].map(row => JSON.stringify(row)).join('\n'));
		};
		await installs(60);
		const at = '2026-12-23T01:00:00Z', later = '2026-12-23T04:00:00Z';
		const job = (device: string, last_started_at: string, last_result: string, status: 'waiting' | 'uncertain' = 'uncertain') => ({ device, interval_seconds: 60, next_due_at: later, last_started_at, last_finished_at: at, last_result, status });
		await rewrite(page, data => { data.schedules = [job('fine', at, 'ok', 'waiting'), job('broken', at, 'Premortem sample failed: no goals'), job('dangling', later, 'ok')]; });
		await page.goto(f.origin + '/agent-company/');
		await page.getByRole('button', { name: 'Links', exact: true }).click();
		const index = page.getByRole('region', { name: 'Installs and schedules', exact: true });
		await page.getByText('Installs and schedules', { exact: true }).click();
		await expect(index).toBeVisible();
		await expect(index).toContainText('Regression · building the board took 2.07× the time of the previous record');
		await expect(index.getByRole('heading')).toHaveText(['Did the last install slow the board?', 'Did the periodic jobs run?']);
		const table = index.getByRole('table', { name: 'Recent installs' });
		await expect(table.locator('tbody code')).toHaveText(['89abcde', '0123456']);
		await expect(table.locator('td')).toHaveText(['310.0', '1m 32s', '0s', '6m 59s', '150.0', '—', '—', '—']);
		await expect(table.getByRole('link')).toHaveAttribute('href', 'https://github.com/spilist/agent-company/actions/runs/1234');
		await expect(index.locator('.item')).toHaveText([/^fine\s*ok · last/, /^broken\s*Premortem sample failed: no goals/, /^dangling\s*ok · a run started and has not finished/]);
		await page.getByText(/^Prompts/).click();
		const prompt = page.locator('details.group').filter({ has: page.getByText(/^Prompts/) }).getByText('member', { exact: true });
		await expect(prompt).toBeVisible();
		for (let read = 0; read < 2; read++) await page.waitForResponse('**/api/state');
		await expect(prompt, 'a refresh keeps the list the reader opened').toBeVisible();
		const overflow = () => page.getByRole('region', { name: 'Links', exact: true }).evaluate(el => el.scrollWidth - el.clientWidth);
		expect(await overflow()).toBeLessThanOrEqual(0);
		await installs(3 * 86400);
		await page.reload();
		await page.getByText('Installs and schedules', { exact: true }).click();
		await expect(index).toContainText('stale 89abcdef12');
		for (const width of [1024, 1280, 1440, 1920]) {
			await page.setViewportSize({ width, height: 800 });
			expect(await overflow(), String(width)).toBeLessThanOrEqual(0);
		}
	} finally { await page.unrouteAll({ behavior: 'ignoreErrors' }); await f.close(); }
});
test('Links names who took the work, not who must answer or who is main now', async ({ page }) => {
	test.setTimeout(60000);
	const f = new Fixture();
	await f.start();
	try {
		const { catalogue } = JSON.parse(execFileSync(resolve('../target/debug/ac'), ['company', 'describe', '--json', resolve('../docs/Company Vocabulary.yaml')], { encoding: 'utf8' })) as { catalogue: { concepts: Record<string, { kind: string; label: string }> } };
		const roles = ['commander', 'main', 'member', 'task_force'].map(id => catalogue.concepts[id]!.label);
		expect(Object.values(catalogue.concepts).filter(c => c.kind === 'role').map(c => c.label).sort()).toEqual([...roles].sort());
		await f.connect(page);
		await f.say(page);
		await f.enroll();
		const thread = (await f.state()).comments[0].thread, basisOf = async (id: string) => (await f.thread(id)).basis;
		const source = (await f.state()).comments[0].source, mission = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: await basisOf(thread), mission: null, mission_revision: null, title: 'First use works', intent: 'A map.', source, reason: 'Interpret the original request' })).result.object as string;
		const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: await basisOf(thread), mission, mission_revision: 1, title: 'Map the first use', requirements: 'One map.', consumer: 'commander', session: 'fixture-codex' })).result.object as string;
		const expected = async () => (await f.thread(task)).basis.task!.expected;
		const take = async (actor: string) => f.apply(actor, { operation: 'take', task, expected: await expected() });
		const reading = (host: string, name: string | null, fresh = true, task_ = task, sortie: string | null = null) => ({ host, fresh, local: false, checked_at: 1, agents: [], members: [{ slot: 1, agent: 'codex', name, task: task_, sortie, class: 'running', kinds: [], advanced_at: 1, sampled_at: 1 }] }) as unknown as Machine;
		const taken = (await take('fixture-codex')).result.key as string;
		let machines = [reading('first-host', 'fixture-codex', true, task, taken)];
		let landing = '';
		await rewrite(page, data => {
			data.seat = { enabled: true, skip: [], version: 0, machines };
			for (const goal of data.goals) for (const { task, title } of goal.work) if (task === landing) data.home!.blocked.push({ mission: goal.mission, task, title, thread: task, state: 'queue_blocked', reason: 'Not in the landing queue', who: 'commander', main: false, former: false } as HomeBlock);
		});
		const role = (name: string) => page.getByRole('region', { name, exact: true }), member = role('Member'), holder = (name: string) => role(name).locator('.holder');
		await page.goto(f.origin + '/agent-company/?links');
		await expect(page.getByRole('region', { name: 'Organisation', exact: true }).getByRole('heading', { level: 3 })).toHaveText(roles);
		await expect(holder('Task force')).toHaveText('None recorded the board keeps no record of one');
		await expect(holder('Commander')).toHaveText('You no decision on Home and no report to judge');
		await expect(holder('Member')).toHaveText('main on first-host');
		const firstQuestion = await f.apply('fixture-codex', { operation: 'question', thread, basis: await basisOf(thread), body: 'Which map?', options: ['Short'], respondent: 'commander', affects: [{ kind: 'task', id: task }], supersedes: null });
		await expect(holder('Commander')).toHaveText('You 1 decision on Home');
		await expect(holder('Member')).toHaveText('main on first-host');
		await expect(member.getByRole('link', { name: 'Map the first use' })).toHaveAttribute('href', new RegExp('/' + task + '$'));
		const main = (await f.state()).commissions[0];
		await f.apply('fixture-claude', { operation: 'bind', commission: main.id, generation: main.generation, session: 'fixture-claude', reason: 'Take over.', evidence: [{ reference: 'fixture', observation: 'Registered identity.' }] });
		await expect(holder('Member')).toHaveText('former main on first-host');
		await expect(holder('Operations officer')).toHaveText('main no report waits for its judgement');
		await f.apply('commander', { operation: 'revise', task, expected: await expected(), title: 'Map the first use', requirements: 'One map.', consumer: 'commander', reason: 'Hand it over.' });
		await f.apply('fixture-claude', { operation: 'assign', thread: task, generation: (await f.thread(task)).generation, expected: await expected(), session: 'fixture-claude', reason: 'Hand it over.' });
		await f.apply('commander', { operation: 'withdraw_question', thread, question: firstQuestion.key, reason: 'The successor can take the work.' });
		const turn = (await take('fixture-claude')).result.key as string;
		await f.apply('fixture-claude', { operation: 'question', thread, basis: await basisOf(thread), body: 'Which map?', options: ['Short'], respondent: 'commander', affects: [{ kind: 'task', id: task }], supersedes: null });
		machines = [reading('first-host', 'fixture-claude'), reading('old-host', 'fixture-claude', false, task, turn), reading('second-host', 'fixture-claude', true, task, turn)];
		await expect(holder('Member')).toHaveText('main on second-host');
		machines = machines.slice(0, 2);
		await expect(holder('Member')).toHaveText('main no current reading names the machine');
		machines = [reading('earlier-host', null, true, task, 'an-earlier-turn'), reading('cron-host', null, true, task, turn)];
		await expect(holder('Member')).toHaveText('main on cron-host');
		const judged = (await f.apply('fixture-claude', { operation: 'open', title: 'Judge the map', body: 'Start.', requirements: 'One map.', session: null, consumer: 'commander' })).result.object as string, basis = async () => (await f.thread(judged)).basis.task!.expected;
		const sortie = (await f.apply('fixture-claude', { operation: 'take', task: judged, expected: await basis() })).result.key;
		await expect(holder('Member').filter({ hasText: 'Unknown' })).toHaveText('Unknown no current reading names the worker');
		machines = [reading('third-host', 'fixture-claude', true, judged, sortie)];
		await expect(holder('Member').filter({ hasText: 'on third-host' })).toHaveText('main on third-host');
		const standing = async () => (await f.state()).goals.flatMap(goal => goal.work).find(w => w.task === judged)!.standing;
		const report = async (turn: string, status: string, commit: string | null) => (await f.apply('fixture-claude', { operation: 'report', task: judged, expected: await basis(), sortie: turn, summary: 'Drawn.', gate: { status, observation: 'Read the map.' }, evidence: [{ reference: 'fixture', observation: 'Read the map.' }], commit })).result.key;
		const failed = await report(sortie, 'fail', null);
		expect(await standing()).toContain('Gate failed');
		await expect(holder('Commander')).toHaveText('You 1 decision on Home · 1 report to judge');
		await f.apply('commander', { operation: 'assess', task: judged, expected: await basis(), report: failed, verdict: 'reject', summary: 'Draw it again.', evidence: [{ reference: 'fixture', observation: 'The gate failed.' }] });
		await expect(holder('Commander')).toHaveText('You 1 decision on Home');
		const again = (await f.apply('fixture-claude', { operation: 'take', task: judged, expected: await basis() })).result.key;
		landing = judged;
		await report(again, 'pass', 'a'.repeat(40));
		await expect(holder('Commander')).toHaveText('You 1 decision on Home · 1 report to judge');
		const paused = (await f.apply('fixture-claude', { operation: 'open', title: 'Colour the map', body: 'Start.', requirements: 'One colour.', session: 'fixture-claude', consumer: 'commander' })).result.object as string, now = async () => (await f.thread(paused)).basis.task!.expected;
		const begun = (await f.apply('fixture-claude', { operation: 'take', task: paused, expected: await now() })).result.key;
		await f.apply('fixture-claude', { operation: 'wait', task: paused, expected: await now(), sortie: begun, reason: 'No paint.', resume_when: 'Paint arrives.', uncertain: false, commit: 'a'.repeat(40) });
		expect((await f.state()).waiting).toContainEqual(expect.objectContaining({ task: paused, phase: 'waiting', session: 'fixture-claude' }));
		await role('Commander').getByRole('link', { name: 'Judge the map' }).press('Enter');
		await expect(page).toHaveURL(new RegExp('/' + judged + '$'));
		await expect(page.getByRole('button', { name: 'Close conversation', exact: true })).toBeVisible();
		await page.goto(f.origin + '/agent-company/?links');
		await expect(holder('Operations officer')).toHaveText('main no report waits for its judgement');
		await page.evaluate(([key, token]) => sessionStorage.setItem(key!, token!), [workspaceAccessKey, readFileSync(join(f.store, 'credentials/fixture-codex.key'), 'utf8').trim()]);
		await page.reload();
		await expect(holder('Commander')).toHaveText('Commander what waits for the commander is not counted here');
		await member.getByRole('link', { name: 'Map the first use' }).press('Enter');
		await expect(page).toHaveURL(new RegExp('/' + task + '$'));
		await expect(page.getByRole('button', { name: 'Close conversation', exact: true })).toBeVisible();
	} finally { await page.unrouteAll({ behavior: 'ignoreErrors' }); await f.close(); }
});

test.use({ locale: 'ko-KR' });

test('Links puts the latest publication in the first viewport and remembers verified reading', async ({ page, browser }) => {
	test.setTimeout(90000);
	const f = new Fixture();
	await f.start();
	try {
		await f.connect(page);
		await f.say(page);
		await f.enroll();
		const waiting = (await f.apply('fixture-codex', { operation: 'open', title: 'Reading demo', body: 'Wait for an answer.', requirements: 'Ask once.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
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
		const id = await publish(f, thread, 'Architecture', markdown);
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
		const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Record the alternate route.' })).result.thread;
		const archived = await publish(f, other, 'Related notes', 'Earlier instructions.');
		await f.apply('fixture-codex', { operation: 'comment', thread: other, body: 'Revise the earlier instructions.' });
		const second = await publish(f, other, 'Related notes', 'Read the operating notes alongside the decision.');
		const earlierPath = (await f.state()).wiki.publications.find(p => p.id === archived)!.path;
		const prose = 'A paragraph about the project.\n\n'.repeat(30);
		const id = await publish(f, thread, 'Operating notes', [
			'## Start', '```mermaid\nflowchart TD\nA --> B\n```', prose, '## Middle', 'See Related notes here.',
			'`' + earlierPath + '`', '[prior edition](?wiki=' + archived + ')', 'Core Operating Principles', '`docs/Decisions.md`', '[pinned](https://github.com/spilist/agent-company/blob/abc123/docs/Decisions.md)',
			'[foreign](https://example.com/docs/Decisions.md)', '[missing](docs/Missing.md)', '[explicit](?wiki=' + second + ')',
			'```\nRelated notes\n```', prose
		].join('\n\n'));
		if (!linuxFiles) { await expectLockedFiles(f, 'ac', 'docs/Decisions.md'); await serveFiles(page, f, ['docs/Core Operating Principles.md', 'docs/Decisions.md', 'docs/adr/State Ownership.md', 'docs/design/Initial Design Research.md'].map(path => checkoutFile(resolve('..'), 'ac', path))); }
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
			await page.route('**/api/repo-file?*', async route => { const url = new URL(route.request().url()); if (url.origin !== f.origin || url.pathname !== '/agent-company/api/repo-file' || url.searchParams.get('repo') !== 'ac' || url.searchParams.get('path') !== 'docs/Decisions.md') return route.fallback(); await gate.promise; await route.fulfill({ status: 404 }); }, { times: 1 });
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
			if (!linuxFiles) await refusedFile(page);
			await back.click();
			const pending = Promise.withResolvers<void>();
			const started = Promise.withResolvers<void>();
			await page.route('**/api/repo-file?*', async route => {
				const url = new URL(route.request().url());
				if (url.origin !== f.origin || url.pathname !== '/agent-company/api/repo-file' || url.searchParams.get('repo') !== 'ac' || url.searchParams.get('path') !== 'docs/Decisions.md') return route.fallback();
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
test('references stay in the checkout being read, and whole inline code respects collisions, access and reading history', async ({ page }) => {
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
		if (!linuxFiles) { await expectRefusal(f, page, 'overlord', 'docs/Panes.md'); const repo = join(f.directory, 'overlord'); await serveFiles(page, f, [checkoutFile(repo, 'overlord', 'docs/design/Guide.md'), checkoutFile(repo, 'overlord', 'docs/design/reviews/Reader History.md'), checkoutFile(repo, 'overlord', 'docs/Install.md'), checkoutFile(repo, 'overlord', 'docs/Panes.md'), checkoutFile(resolve('..'), 'ac', 'docs/Decisions.md')]); }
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
		await page.goto(f.origin + '/agent-company/');
		const thread = await f.say(page, 'Review the reading list.');
		await f.enroll();
		const id = await publish(f, thread, 'Reading list', '`Decisions` and `./docs/Decisions.md:2–4` and `Decisions / Review` and `docs/Install.md` and `.private/Secret.md` and `./.private/Secret.md` and `web/Workspace.md` and `X/Runbook.md`');
		const state = await f.state();
		const article = state.wiki.publications[0];
		for (const other of ['one', 'two']) state.wiki.publications.push({ ...article, id: other, title: 'Decisions / Review', html: '<p>Draft</p>' });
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
    trend: [{ at: 1797672600, view: 'board', encoding: 'gzip', build_ms: 900, first_ms: 900, raw_bytes: 9000000, encoded_bytes: 9000000 }, { at: 1797672676, view: 'first', encoding: 'gzip', build_ms: 400, first_ms: 420, raw_bytes: 2000000, encoded_bytes: 1100000 }],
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
    await expect(page.getByRole('columnheader')).toHaveText(['Reading', 'Page', 'Until the headers are ready, limit 300 ms on the phone page', 'In the server', 'Size sent, limit 1 MB compressed on the phone page']);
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

test.describe('Browser timings', () => {
	test.use({ locale: 'en-US', viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

	async function frames(page: Page) {
		await page.evaluate(() => new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
	}

	async function fold(page: Page) {
		await page.getByText('Installs and schedules', { exact: true }).click();
		await page.getByText('Display and typing time on this device', { exact: true }).click();
		const panel = page.getByRole('region', { name: 'Browser timings' });
		await expect(panel).toBeVisible();
		return panel;
	}

	async function index(page: Page) {
		const close = page.getByRole('button', { name: 'Close conversation', exact: true });
		if (await close.isVisible()) await close.click();
		await page.getByRole('button', { name: 'Links', exact: true }).click();
		return fold(page);
	}

	test('foreground board and edit estimates include delayed work and survive a visit', async ({ page }) => {
		test.setTimeout(60000);
		const f = await started(page);
		try {
			await expect(await index(page)).toContainText('First view · 0 samples · Not measured yet');
			const reads = await recordState(page);
			let delay = 0;
			await page.route('**/api/state', async route => {
				if (route.request().headers()['ac-view'] === 'first' && delay) await new Promise(done => setTimeout(done, delay));
				await route.continue();
			});
			const root = f.origin + '/agent-company/';
			for (delay of [0, 800]) {
				await page.goto(root);
				await expect(page.locator('.first-read button')).toBeEnabled();
				await frames(page);
				expect([...new Set(reads.map(read => read.view))]).toEqual(['first']);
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
			await page.goto(root + '?links');
			await fold(page);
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
