// Perf collector and 1.5x day-over-day gate (legacy bin/perf_metrics.py:18,85,89).
//
// Record lives in STORE/evidence/perf-series.jsonl — outside the checkout,
// git-untracked, and excluded from look/upgrade copies. Nothing here writes
// under web/src/. The series is JSONL, one sample per line:
//   {at, source, board_open_ms, key_ms, comment_ms, verify_s, ci_queue_s, ci_run_s, ci_n, ci_ids}
// Bound: 30 days and 1000 rows, oldest dropped first. Writes are flock-guarded
// with a non-blocking lock file; if another writer holds it the round is
// skipped (watch check must stay under 10 seconds).
//
// Modes:
//   node perf-trend.mjs --series /abs/store/evidence/perf-series.jsonl [--perf-json f] [--verify-json f] [--spec-json f] [--queue-json f]
//       collect: read probes (look perf.json) + spec artifact + verify wall + one bounded gh call +
//       queue median from the company-stats snapshot, append one row. --spec-json fills null
//       felt-speed slots from web/tests/perf.spec.ts output; --queue-json is the snapshot file
//       (web/src/company-stats.json) and is read only when its date is within 2 days, else null.
//   node perf-trend.mjs --check --series /abs/store/evidence/perf-series.jsonl
//       check-only (watch): read file, compute prev medians, exit 0/1. No gh, no writes.
//       A latest sample older than 48h exits 2 (watch reports unknown, not ok).
//   --series is required and must be absolute. Checkout paths are refused.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync, unlinkSync } from 'node:fs';
import { dirname, isAbsolute, resolve } from 'node:path';

const DAY = 86_400_000;
const KEEP_DAYS = 30;
const MAX_ROWS = 1000;
const REGRESSION = 1.5;
const FLOORS = { board_open_ms: 100, key_ms: 100, comment_ms: 100, verify_s: 30, ci_queue_s: 10, ci_run_s: 60 };
const METRICS = Object.keys(FLOORS);

function arg(name, fallback = undefined) {
  const i = process.argv.indexOf(name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
}

const checkOnly = process.argv.includes('--check');
const seriesArg = arg('--series', process.env.AC_PERF_SERIES);
if (!seriesArg || !isAbsolute(seriesArg)) {
  console.error('perf-trend: --series with an absolute path is required (STORE/evidence/perf-series.jsonl).');
  process.exit(2);
}
const series = resolve(seriesArg);
if (series.includes('/web/src/') || series.endsWith('/web/src/perf-series.jsonl')) {
  console.error('perf-trend: series inside the checkout (web/src) is refused; use STORE/evidence.');
  process.exit(2);
}
if (!series.includes('/evidence/')) {
  console.error('perf-trend: series must live under an evidence directory.');
  process.exit(2);
}

function fail(msg) {
  console.error(`perf check cannot tell: ${msg}`);
  process.exit(2);
}

function median(values) {
  const nums = values.filter(v => typeof v === 'number' && Number.isFinite(v)).sort((a, b) => a - b);
  if (!nums.length) return null;
  const m = Math.floor(nums.length / 2);
  return nums.length % 2 ? nums[m] : (nums[m - 1] + nums[m]) / 2;
}

function parseSeries() {
  if (!existsSync(series)) return [];
  const rows = [];
  for (const line of readFileSync(series, 'utf8').split('\n')) {
    if (!line.trim()) continue;
    try {
      const row = JSON.parse(line);
      if (row && typeof row.at === 'string') rows.push(row);
    } catch {
      // A half-written tail line (concurrent writer) is skipped, never fatal.
    }
  }
  rows.sort((a, b) => String(a.at).localeCompare(String(b.at)));
  return rows;
}

function windows(now) {
  return { d24: [now - DAY, now], prev: [now - 2 * DAY, now - DAY] };
}

function prevMedians(rows, now) {
  const w = windows(now);
  const d24 = rows.filter(r => { const t = Date.parse(r.at); return t > w.d24[0] && t <= w.d24[1]; });
  const prev = rows.filter(r => { const t = Date.parse(r.at); return t > w.prev[0] && t <= w.prev[1]; });
  const out = { d24_n: d24.length, prev_n: prev.length, medians: {}, prev_medians: {}, d24_medians: {} };
  for (const m of METRICS) {
    out.d24_medians[m] = median(d24.map(r => r[m]));
    out.prev_medians[m] = median(prev.map(r => r[m]));
  }
  out.medians = out.prev_medians;
  return out;
}

// --- check-only mode (watch, under 10s) ---
if (checkOnly) {
  const now = Date.now();
  const rows = parseSeries();
  const { prev_n, prev_medians, d24_medians } = prevMedians(rows, now);
  const latest = rows.at(-1);
  if (!latest) {
    console.log('판단 보류, 표본 0/2 — 수집 중');
    process.exit(0);
  }
  if (now - Date.parse(latest.at) > 2 * DAY) {
    console.log(`perf stale: last sample ${latest.at} (>48h ago), collector stopped`);
    process.exit(2);
  }
  if (prev_n < 2) {
    console.log(`판단 보류, 표본 ${prev_n}/2 — 전일 표본 없음`);
    process.exit(0);
  }
  for (const m of METRICS) {
    const prev = prev_medians[m];
    const cur = d24_medians[m];
    if (prev == null || cur == null) continue;
    if (prev < FLOORS[m]) continue;
    if (cur > REGRESSION * prev) {
      console.log(`perf regression: ${m} ${cur} > ${REGRESSION}x ${prev}`);
      process.exit(1);
    }
  }
  console.log('perf ok');
  process.exit(0);
}

// --- collect mode ---
const perfJson = arg('--perf-json');
const verifyJson = arg('--verify-json', 'target/perf-verify.json');
const specJson = arg('--spec-json', process.env.AC_SPEC_JSON ?? 'target/perf-spec.json');
const queueJson = arg('--queue-json', process.env.AC_QUEUE_JSON ?? '');
let probes = {};
if (perfJson && existsSync(perfJson)) {
  try { probes = JSON.parse(readFileSync(perfJson, 'utf8')); } catch { fail(`perf-json unreadable: ${perfJson}`); }
} else if (perfJson) {
  fail(`perf-json not found: ${perfJson}`);
}
// The always-on perf.spec artifact fills null felt-speed slots from the fixture leg.
// CI uploads it as an artifact; the host collect step downloads it and passes --spec-json.
// It carries an `at` stamp; older than a day is stale and ignored (same rule as verify).
if (specJson && existsSync(specJson)) {
  try {
    const spec = JSON.parse(readFileSync(specJson, 'utf8'));
    const fresh = !spec.at || (Date.now() - Date.parse(spec.at) >= 0 && Date.now() - Date.parse(spec.at) < DAY);
    if (fresh) {
      for (const m of ['board_open_ms', 'key_ms', 'comment_ms']) {
        if (typeof probes[m] !== 'number' && typeof spec[m] === 'number') probes[m] = spec[m];
      }
      if (!probes.source && typeof spec.source === 'string') probes.source = spec.source;
    }
  } catch { fail(`spec-json unreadable: ${specJson}`); }
}

let verify_s = null;
if (verifyJson && existsSync(verifyJson)) {
  try {
    const v = JSON.parse(readFileSync(verifyJson, 'utf8'));
    const at = v.at ?? v.ended_at ?? null;
    const wall = v.wall_s ?? v.verify_wall_s ?? null;
    if (typeof wall === 'number' && at) {
      const age = Date.now() - Date.parse(at);
      if (age >= 0 && age < DAY) verify_s = wall;
    } else if (typeof wall === 'number' && !at) {
      verify_s = wall;
    }
  } catch { fail(`verify-json unreadable: ${verifyJson}`); }
}

// Bounded gh: one call, 30s timeout. Failure → null, never fatal.
// Only successful completed runs count; skipped 20s main stabs and cancelled runs are excluded.
// The 100-run limit is the collector's window before the 24h filter, documented as truncation.
let ci_queue_s = null, ci_run_s = null, ci_n = 0, ci_ids = [];
try {
  const raw = execFileSync('gh', ['run', 'list', '--repo', 'spilist/agent-company', '--limit', '100', '--json', 'databaseId,createdAt,updatedAt,status,conclusion,headBranch'], { encoding: 'utf8', timeout: 30_000 });
  const runs = JSON.parse(raw).filter(r => r.status === 'completed' && r.conclusion === 'success');
  const now = Date.now();
  const d24 = runs.filter(r => { const t = Date.parse(r.createdAt); return t > now - DAY; });
  const secs = d24.map(r => Math.max(0, (Date.parse(r.updatedAt) - Date.parse(r.createdAt)) / 1000)).filter(Number.isFinite);
  ci_n = d24.length;
  ci_run_s = median(secs);
  ci_ids = d24.slice(0, 3).map(r => r.databaseId);
} catch {
  ci_queue_s = null; ci_run_s = null; ci_n = 0; ci_ids = [];
}
// Queue comes only from the company-stats snapshot (per-run queue_seconds), never from
// run-list createdAt. A snapshot older than 2 days is stale and yields null ("no snapshot").
if (queueJson && existsSync(queueJson)) {
  try {
    const snap = JSON.parse(readFileSync(queueJson, 'utf8'));
    const age = snap.date ? Date.now() - Date.parse(`${snap.date}T00:00:00Z`) : Infinity;
    if (age < 2 * DAY) {
      const queues = [];
      for (const pr of snap.ci ?? []) {
        for (const run of pr.runs ?? []) {
          if (typeof run.queue_seconds === 'number' && Number.isFinite(run.queue_seconds)) queues.push(run.queue_seconds);
        }
      }
      ci_queue_s = median(queues);
    } else {
      ci_queue_s = null;
    }
  } catch { ci_queue_s = null; }
}

const now = new Date().toISOString();
const row = {
  at: now,
  source: probes.source ?? 'host collector',
  board_open_ms: typeof probes.board_open_ms === 'number' ? probes.board_open_ms : null,
  key_ms: typeof probes.key_ms === 'number' ? probes.key_ms : null,
  comment_ms: typeof probes.comment_ms === 'number' ? probes.comment_ms : null,
  verify_s,
  ci_queue_s,
  ci_run_s,
  ci_n,
  ci_ids,
};

// flock non-blocking with stale-lock expiry (5 minutes)
const lockPath = `${series}.lock`;
try {
  const { statSync, unlinkSync: _u } = await import('node:fs');
  try {
    const st = statSync(lockPath);
    if (Date.now() - st.mtimeMs > 5 * 60_000) {
      try { _u(lockPath); } catch {}
    }
  } catch {}
} catch {}
let lockFd = null;
try {
  const { openSync } = await import('node:fs');
  lockFd = openSync(lockPath, 'wx');
} catch {
  console.log('perf collector skipped: another writer holds the series');
  process.exit(0);
}
try {
  const existing = parseSeries();
  existing.push(row);
  const cutoff = Date.now() - KEEP_DAYS * DAY;
  const kept = existing.filter(r => Date.parse(r.at) > cutoff).slice(-MAX_ROWS);
  mkdirSync(dirname(series), { recursive: true });
  const tmp = `${series}.tmp-${process.pid}`;
  writeFileSync(tmp, kept.map(r => JSON.stringify(r)).join('\n') + '\n');
  renameSync(tmp, series);
  console.log(`appended ${row.at} to ${series} (${kept.length} rows)`);
} finally {
  if (lockFd != null) {
    try { const { closeSync } = await import('node:fs'); closeSync(lockFd); } catch {}
    try { unlinkSync(lockPath); } catch {}
  }
}
