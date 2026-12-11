import { test, expect, type Browser, type Page } from '@playwright/test';
import { mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

const shots = resolve('../target/web-test-results');

async function openIndex(page: Page) {
	const close = page.getByRole('button', { name: 'Close conversation', exact: true });
	if (await close.isVisible()) await close.click();
	await page.getByRole('button', { name: 'Main links', exact: true }).click();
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
	const first = await f.apply('fixture-codex', { operation: 'take', task: waiting, expected: f.thread(waiting).basis.task!.expected });
	await f.apply('fixture-codex', { operation: 'wait', task: waiting, expected: f.thread(waiting).basis.task!.expected, sortie: first.result.key, reason: 'Need a main answer.', resume_when: 'Main replies.', uncertain: false, commit: null });
	await f.apply('commander', { operation: 'revise', task: waiting, expected: f.thread(waiting).basis.task!.expected, title: 'Company stats wait demo', requirements: 'Show the wait gap.', consumer: 'commander', reason: 'Resume after the answer.' });
	await f.apply('fixture-codex', { operation: 'take', task: waiting, expected: f.thread(waiting).basis.task!.expected });
	// A task whose report marks itself partial: one delivered sortie, one partial.
	const partial = (await f.apply('fixture-codex', { operation: 'open', title: 'Company stats partial demo', body: 'Partial report.', requirements: 'Show the partial marker.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
	const taken = await f.apply('fixture-codex', { operation: 'take', task: partial, expected: f.thread(partial).basis.task!.expected });
	await f.apply('fixture-codex', { operation: 'report', task: partial, expected: f.thread(partial).basis.task!.expected, sortie: taken.result.key, summary: '부분 구현을 커밋했습니다.', evidence: [{ reference: 'browser fixture', observation: 'Partial result.' }], commit: null });
	return { f, waiting, partial };
}

async function checkIndex(browser: Browser, width: number, height: number, name: string) {
	const context = await browser.newContext({ viewport: { width, height } });
	const page = await context.newPage();
	const { f, waiting } = await buildFixture(page);
	try {
		const index = await openIndex(page);
		await expect(index).toContainText('Workers per task');
		await expect(index).toContainText('2 tasks · 3 workers · 1 reported · 1 waiting · 0 uncertain · 1 without report · 1/1 partial · 1 waits with a next worker');
		await expect(index).toContainText('Waiting for main');
		await expect(index).toContainText(waiting);
		await expect(index).toContainText('기록 없음');
		await expect(index).toContainText('Performance trend');
		await expect(index).toContainText('수집 중');
		await expect(index).toContainText('CI per pull request');
		await expect(index).toContainText('PR #129');
		await expect(index).toContainText('Code growth');
		await expect(index).toContainText('9시 회고');
		await expect(index).toContainText('Prompts');
		await expect(index).toContainText('member');
		await expect(index).toContainText('Automatic devices');
		await expect(index).toContainText('ac workspace watch');
		// The partial task names its partial report once its details open.
		await index.getByText('Company stats partial demo').click();
		await expect(index).toContainText('partial');
		// No 390px/1280px overflow on the index itself.
		const overflow = await index.evaluate(node => node.scrollWidth - node.clientWidth);
		expect(overflow).toBeLessThanOrEqual(0);
		await index.screenshot({ path: join(shots, `company-stats-${name}.png`) });
		await page.screenshot({ path: join(shots, `company-stats-${name}-view.png`) });
		await context.close();
	} finally { await f.close(); }
}

test('company index shows worker statistics from journal records at 1280px', async ({ browser }) => {
	await checkIndex(browser, 1280, 800, '1280');
});

test('company index shows worker statistics from journal records at 390px', async ({ browser }) => {
	await checkIndex(browser, 390, 664, '390');
});

test('company index shows performance trend with previous medians at 390px', async ({ browser }) => {
	const context = await browser.newContext({ viewport: { width: 390, height: 664 } });
	const page = await context.newPage();
	const f = new Fixture();
	await f.start();
	try {
		await f.connect(page);
		await f.say(page);
		await f.enroll();
		// Seed evidence: 2 prev-day samples + 1 latest, so prev medians compute.
		const { mkdirSync, writeFileSync } = await import('node:fs');
		const now = Date.now();
		const rows = [
			{ at: new Date(now - 30 * 3600 * 1000).toISOString(), source: 'installed-build look', board_open_ms: 1000.5, key_ms: 100, comment_ms: 200, verify_s: 100, ci_queue_s: 20.5, ci_run_s: 400.5, ci_n: 10, ci_ids: [1] },
			{ at: new Date(now - 28 * 3600 * 1000).toISOString(), source: 'installed-build look', board_open_ms: 1200.5, key_ms: 120, comment_ms: 220, verify_s: 110, ci_queue_s: 22.5, ci_run_s: 420.5, ci_n: 10, ci_ids: [2] },
			{ at: new Date(now - 2 * 3600 * 1000).toISOString(), source: 'installed-build look', board_open_ms: 1100.5, key_ms: 110, comment_ms: 210, verify_s: 105, ci_queue_s: 21.5, ci_run_s: 410.5, ci_n: 10, ci_ids: [3] },
		];
		mkdirSync(join(f.store, 'evidence'), { recursive: true });
		writeFileSync(join(f.store, 'evidence', 'perf-series.jsonl'), rows.map(r => JSON.stringify(r)).join('\n') + '\n');
		const index = await openIndex(page);
		await expect(index).toContainText('Performance trend');
		await expect(index).toContainText('Board open');
		await expect(index).toContainText('1100.5ms');
		await expect(index).toContainText('prev 1100.5ms');
		await expect(index).toContainText('CI queue median');
		await expect(index).toContainText('runs 3');
		const overflow = await index.evaluate(node => node.scrollWidth - node.clientWidth);
		expect(overflow).toBeLessThanOrEqual(0);
		await context.close();
	} finally { await f.close(); }
});
