// Generates the 2026-12-10 company index snapshot (web/src/company-stats.json)
// from existing records only: GitHub pull request runs, git history, the
// file length totals, and this host's timer units. Run with:
//   node web/scripts/company-stats.mjs
// It writes JSON and prints the source commands; it never invents a number.
// A missing source is written as null or an empty list, never estimated.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';

const ROOT = resolve(import.meta.dirname, '..', '..');
const REPO = 'spilist/agent-company';
const DATE = '2026-12-10';
const OUT = join(ROOT, 'web/src/company-stats.json');

function run(command, args) {
	return execFileSync(command, args, { encoding: 'utf8', cwd: ROOT });
}

// KST (UTC+9) calendar day of an Instant, since the judgement day is 2026-12-10 in Korea.
export function kstDay(iso) {
	const time = new Date(iso).getTime();
	if (!Number.isFinite(time)) return '';
	return new Date(time + 9 * 3600_000).toISOString().slice(0, 10);
}

function seconds(start, end) {
	const a = new Date(start).getTime();
	const b = new Date(end).getTime();
	if (!Number.isFinite(a) || !Number.isFinite(b) || b < a) return null;
	return Math.round((b - a) / 1000);
}

// --- Pull requests and CI runs -------------------------------------------------
const prs = JSON.parse(
	run('gh', ['pr', 'list', '--repo', REPO, '--state', 'all', '--limit', '100', '--json', 'number,title,state,createdAt,updatedAt,mergedAt,headRefName,url']),
).filter((pr) => kstDay(pr.createdAt) === DATE);

// One run list for every branch, then job timings for the runs that matter.
const allRuns = JSON.parse(
	run('gh', ['run', 'list', '--repo', REPO, '--limit', '300', '--json', 'databaseId,headBranch,status,conclusion,createdAt,url']),
);
const byBranch = new Map();
for (const item of allRuns) {
	byBranch.set(item.headBranch, [...(byBranch.get(item.headBranch) ?? []), item]);
}

// --- Merge-into-branch (refresh) commits and revert commits from git ----------
const log = run('git', ['log', '--all', '--format=%H%x09%ad%x09%s', '--date=iso-strict', '--since=2026-11-29']);
const revertLog = run('git', ['log', '--all', '--format=%H', '--grep=^Revert ', '--since=2026-11-01']);
const revertCommitsInRange = revertLog.split('\n').filter(Boolean).length;
const refreshByBranch = new Map();
for (const line of log.split('\n')) {
	const match = line.match(/^([0-9a-f]{40})\t([^ \t]+)\tMerge branch 'main' into (\S+)/);
	if (!match) continue;
	const [, commit, at, branch] = match;
	refreshByBranch.set(branch, [...(refreshByBranch.get(branch) ?? []), {
		commit,
		url: `https://github.com/${REPO}/commit/${commit}`,
		at,
	}]);
}

const ci = [];
for (const pr of prs.sort((a, b) => a.number - b.number)) {
	const runs = (byBranch.get(pr.headRefName) ?? [])
		.filter((item) => item.status === 'completed')
		.slice(0, 8);
	const runRows = [];
	for (const item of runs) {
		const detail = JSON.parse(run('gh', ['run', 'view', String(item.databaseId), '--repo', REPO, '--json', 'createdAt,jobs']));
		const jobs = (detail.jobs ?? []).filter((job) => job.startedAt && job.completedAt);
		const first = jobs.sort((a, b) => new Date(a.startedAt) - new Date(b.startedAt))[0];
		const last = [...jobs].sort((a, b) => new Date(a.completedAt) - new Date(b.completedAt)).at(-1);
		runRows.push({
			id: item.databaseId,
			conclusion: item.conclusion,
			queue_seconds: first ? seconds(detail.createdAt, first.startedAt) : null,
			run_seconds: first && last ? seconds(first.startedAt, last.completedAt) : null,
			url: `https://github.com/${REPO}/actions/runs/${item.databaseId}`,
		});
	}
	ci.push({
		pr: pr.number,
		title: pr.title,
		branch: pr.headRefName,
		state: pr.state,
		created_at: pr.createdAt,
		merged_at: pr.mergedAt,
		url: pr.url,
		runs: runRows,
		refresh_commits: refreshByBranch.get(pr.headRefName) ?? [],
	});
}

// --- Weekly handwritten lines from git, growth-gate categories excluded ---------
const stat = run('git', ['log', '--no-merges', '--numstat', '--format=COMMIT %ad', '--date=short', '--since=2026-12-01']);
const weeks = new Map();
let weekKey = '';
for (const line of stat.split('\n')) {
	if (line.startsWith('COMMIT ')) {
		const day = new Date(`${line.slice(7)}T12:00:00Z`);
		const start = new Date(Date.UTC(day.getUTCFullYear(), day.getUTCMonth(), day.getUTCDate()));
		start.setUTCDate(start.getUTCDate() - ((start.getUTCDay() + 6) % 7));
		weekKey = start.toISOString().slice(0, 10);
		weeks.set(weekKey, weeks.get(weekKey) ?? { week: weekKey, added_handwritten: 0, deleted_handwritten: 0, added_generated: 0 });
		continue;
	}
	const parts = line.split('\t');
	if (parts.length < 3 || !weekKey) continue;
	const added = Number.parseInt(parts[0], 10);
	const deleted = Number.parseInt(parts[1], 10);
	if (!Number.isFinite(added) || !Number.isFinite(deleted)) continue;
	const row = weeks.get(weekKey);
	if (parts[2].includes('generated')) row.added_generated += added;
	else {
		row.added_handwritten += added;
		row.deleted_handwritten += deleted;
	}
}

// --- Current category totals from the existing growth gate ----------------------
const lengthOutput = run('cargo', ['run', '--locked', '--quiet', '--', 'docs', 'check', '--profile', 'files', '--lengths', 'docs']);
const totals_lines = lengthOutput
	.split('\n')
	.map((line) => line.trim())
	.filter((line) => /^(rust|rust-test|lean|tla|generated|docs|web): \d+ lines$/.test(line));

// --- This host's timer units -----------------------------------------------------
const timerDir = join(homedir(), '.config/systemd/user');
const timers = [];
let timerFiles = [];
try {
	timerFiles = readdirSync(timerDir).filter((file) => file.endsWith('.timer')).sort();
} catch {
	// No host timer directory on this machine: the list stays empty.
}
for (const name of timerFiles) {
	try {
		const text = readFileSync(join(timerDir, name), 'utf8');
		const field = (label) => text.match(new RegExp(`^${label}=(.+)$`, 'm'))?.[1].trim() ?? null;
		timers.push({ name, description: field('Description'), schedule: field('OnCalendar') ?? field('OnUnitActiveSec') });
	} catch {
		// An unreadable unit is skipped, never estimated.
	}
}

// --- The company's own periodic devices, from their code homes -------------------
const devices = [
	{ name: 'ac workspace watch', note: 'Standing checks with occurrences; crates/ac-cli/src/workspace/watch' },
	{ name: 'Duty run occurrences', note: 'Ownerless occurrences counted per week; crates/ac-cli/src/workspace/duty' },
	{ name: 'Worker sessions', note: 'Manual start and pass; no timer yet (Worker Sessions step 2); crates/ac-cli/src/workspace/worker' },
];

const snapshot = {
	date: DATE,
	generated_by: 'web/scripts/company-stats.mjs',
	scope: 'Pull requests created on 2026-12-10 KST, their eight newest GitHub runs per branch and refresh commits, weekly git additions since 2026-12-01, and this host\u2019s timer units. Every number links to its source; absent records are null or empty.',
	revert_commits_in_range: revertCommitsInRange,
	ci,
	growth: {
		weeks: [...weeks.values()].sort((a, b) => a.week.localeCompare(b.week)),
		totals_lines,
		note: 'Weekly additions are physical lines from git numstat, generated files excluded (the growth gate classes). Totals lines are the growth gate\u2019s own printed output.',
	},
	timers,
	devices,
};

mkdirSync(join(ROOT, 'web/src'), { recursive: true });
writeFileSync(OUT, `${JSON.stringify(snapshot, null, 2)}\n`);
console.log(`Wrote ${OUT} with ${ci.length} pull requests, ${timers.length} timers, ${weeks.size} weeks.`);
