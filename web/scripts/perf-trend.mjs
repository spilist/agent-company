// Folds installed-build perf captures into the committed trend history and
// evaluates the regression gate. Run with:
//   node web/scripts/perf-trend.mjs [PERF.json]
//   node web/scripts/perf-trend.mjs --check
// Fold mode takes the newest `perf.json` named by the argument, or the one
// under the AC_PERF_OUTDIR capture folder, appends one sample with fresh GitHub
// CI medians to web/src/perf-history.json, and prints the readings JSON.
// --check mode only evaluates the history as it stands, which is what a watch
// check runs between captures. A median above 1.5 times the previous 24-hour
// median is an alert and exits 1; otherwise it exits 0. An absent source is
// written as null, never estimated.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync, readdirSync, existsSync, renameSync } from 'node:fs';
import { join, resolve } from 'node:path';

const ROOT = resolve(import.meta.dirname, '..', '..');
const REPO = 'spilist/agent-company';
const OUT = process.env.AC_PERF_HISTORY ?? join(ROOT, 'web/src/perf-history.json');
const REGRESSION = 1.5;
const KEEP_DAYS = 30;
const MAX_ROWS = 1000;
const DAY = 86_400_000;
const MIN_PREV = 2;
// Floors stop a 3s->5s queue jitter from alerting while holding real misses.
const FLOOR = { board_open_ms: 100, key_ms: 100, comment_ms: 100, verify_s: 30, ci_queue_s: 10, ci_run_s: 60 };

function seconds(start, end) {
  const a = new Date(start).getTime();
  const b = new Date(end).getTime();
  if (!Number.isFinite(a) || !Number.isFinite(b) || b < a) return null;
  return Math.round((b - a) / 1000);
}

function median(values) {
  const rows = values.filter(v => typeof v === 'number' && Number.isFinite(v)).sort((a, b) => a - b);
  if (!rows.length) return null;
  const mid = Math.floor(rows.length / 2);
  return rows.length % 2 ? rows[mid] : Math.round(((rows[mid - 1] + rows[mid]) / 2) * 10) / 10;
}

function readHistory() {
  if (!existsSync(OUT)) return { bound: { days: KEEP_DAYS, max: MAX_ROWS }, samples: [], alerts: [] };
  return JSON.parse(readFileSync(OUT, 'utf8'));
}

function ciMedians() {
  // Only the current window is fetched live; the previous window for the gate
  // comes from the history samples themselves, so a fold stays one list call
  // plus one view per current-window run. Each call is bounded so an offline
  // fold fails fast instead of hanging the capture.
  const list = JSON.parse(execFileSync('gh', ['run', 'list', '--repo', REPO, '--limit', '400', '--json', 'databaseId,status,createdAt'], { encoding: 'utf8', cwd: ROOT, timeout: 30_000 }));
  const now = Date.now();
  const rows = [];
  for (const run of list.filter(r => r.status === 'completed')) {
    // A fresh fold covers the newest window; cap the per-run views so the
    // fold inside `ac workspace look` stays well inside the capture budget.
    if (rows.length >= 80) break;
    if (now - new Date(run.createdAt).getTime() > DAY) continue;
    const detail = JSON.parse(execFileSync('gh', ['run', 'view', String(run.databaseId), '--repo', REPO, '--json', 'createdAt,jobs'], { encoding: 'utf8', cwd: ROOT, timeout: 30_000 }));
    const jobs = (detail.jobs ?? []).filter(j => j.startedAt && j.completedAt);
    if (!jobs.length) continue;
    const first = Math.min(...jobs.map(j => new Date(j.startedAt).getTime()));
    const last = Math.max(...jobs.map(j => new Date(j.completedAt).getTime()));
    rows.push({ id: run.databaseId, queue: seconds(detail.createdAt, new Date(first).toISOString()), run: Math.round((last - first) / 1000) });
  }
  return {
    queue_s: median(rows.map(r => r.queue)),
    run_s: median(rows.map(r => r.run)),
    n: rows.length,
    ids: rows.slice(0, 3).map(r => r.id),
  };
}

function evaluate(history) {
  const samples = history.samples ?? [];
  const alerts = [];
  if (!samples.length) return alerts;
  const latest = samples[samples.length - 1];
  const at = new Date(latest.at).getTime();
  if (!Number.isFinite(at)) return alerts;
  const prev = samples.filter(s => {
    const t = new Date(s.at).getTime();
    return Number.isFinite(t) && t > at - 2 * DAY && t <= at - DAY;
  });
  const metrics = [
    ['board_open_ms', latest.board_open_ms],
    ['key_ms', latest.key_ms],
    ['comment_ms', latest.comment_ms],
    ['verify_s', latest.verify_s],
    ['ci_queue_s', latest.ci_queue_s],
    ['ci_run_s', latest.ci_run_s],
  ];
  for (const [metric, now] of metrics) {
    const prevVals = prev.map(s => s[metric]).filter(v => typeof v === 'number' && Number.isFinite(v));
    const prevMedian = median(prevVals);
    if (typeof now !== 'number' || prevMedian === null || prevMedian <= 0) continue;
    if (prevVals.length < MIN_PREV) continue;
    if (prevMedian < FLOOR[metric]) continue;
    if (now > REGRESSION * prevMedian) {
      alerts.push({ metric, now, prev_median: prevMedian, ratio: Math.round((now / prevMedian) * 100) / 100, at: latest.at, n_prev: prevVals.length });
    }
  }
  return alerts;
}

function prevMedians(history) {
  const samples = history.samples ?? [];
  if (!samples.length) return { prev_n: 0, medians: null };
  const latest = samples[samples.length - 1];
  const at = new Date(latest.at).getTime();
  if (!Number.isFinite(at)) return { prev_n: 0, medians: null };
  const prev = samples.filter(s => {
    const t = new Date(s.at).getTime();
    return Number.isFinite(t) && t > at - 2 * DAY && t <= at - DAY;
  });
  const pick = k => median(prev.map(s => s[k]));
  return {
    prev_n: prev.length,
    medians: {
      board_open_ms: pick('board_open_ms'),
      key_ms: pick('key_ms'),
      comment_ms: pick('comment_ms'),
      verify_s: pick('verify_s'),
      ci_queue_s: pick('ci_queue_s'),
      ci_run_s: pick('ci_run_s'),
    },
  };
}

function newestPerfJson(arg) {
  if (arg) return arg;
  const outdir = process.env.AC_PERF_OUTDIR;
  if (outdir && existsSync(join(outdir, 'perf.json'))) return join(outdir, 'perf.json');
  const target = join(ROOT, 'target');
  if (existsSync(target)) {
    const found = readdirSync(target, { withFileTypes: true })
      .filter(e => e.isDirectory() && e.name.startsWith('look-'))
      .map(e => join(target, e.name, 'perf.json'))
      .filter(p => existsSync(p));
    if (found.length) return found[found.length - 1];
  }
  throw new Error('No perf.json found: pass one as the argument or set AC_PERF_OUTDIR.');
}

function fold(perfPath) {
  const perf = JSON.parse(readFileSync(perfPath, 'utf8'));
  const ci = ciMedians();
  const verifyPath = join(ROOT, 'target/perf-verify.json');
  // A verify wall older than a day is stale and must not be folded as fresh.
  let verifyWall = null;
  if (existsSync(verifyPath)) {
    const v = JSON.parse(readFileSync(verifyPath, 'utf8'));
    const at = new Date(v.at ?? 0).getTime();
    if (Number.isFinite(at) && Date.now() - at <= DAY) verifyWall = v.verify_wall_s ?? null;
  }
  const history = readHistory();
  const at = perf.at ?? new Date().toISOString();
  const sample = {
    at,
    source: `installed-build look ${at}`,
    board_open_ms: perf.boardOpenMs ?? null,
    key_ms: perf.keyVisibleMs ?? null,
    comment_ms: perf.commentMs ?? null,
    verify_s: verifyWall,
    ci_queue_s: ci.queue_s,
    ci_run_s: ci.run_s,
    ci_n: ci.n,
    ci_ids: ci.ids,
  };
  history.samples = [...(history.samples ?? []), sample];
  const newest = new Date(sample.at).getTime();
  history.samples = history.samples
    .filter(s => newest - new Date(s.at).getTime() <= KEEP_DAYS * DAY)
    .slice(-MAX_ROWS);
  history.bound = { days: KEEP_DAYS, max: MAX_ROWS };
  history.alerts = evaluate(history);
  const pm = prevMedians(history);
  history.prev_n = pm.prev_n;
  history.prev_medians = pm.medians;
  history.updated_at = new Date().toISOString();
  mkdirSync(join(ROOT, 'web/src'), { recursive: true });
  // Atomic write: a torn history file would poison the trend gate.
  writeFileSync(`${OUT}.tmp`, JSON.stringify(history, null, 2) + '\n');
  renameSync(`${OUT}.tmp`, OUT);
  return history;
}

function readings(history) {
  const latest = history.samples?.at(-1);
  const alerts = history.alerts ?? [];
  const pm = prevMedians(history);
  return {
    ok: alerts.length === 0,
    at: latest?.at ?? null,
    alerts,
    prev_n: pm.prev_n,
    prev_medians: pm.medians,
    latest: latest ?? null,
    note: pm.prev_n < MIN_PREV && history.samples?.length ? `no prev window yet (${MIN_PREV} needed, have ${pm.prev_n})` : null,
  };
}

const args = process.argv.slice(2);
const history = args.includes('--check') ? readHistory() : fold(newestPerfJson(args.find(a => !a.startsWith('--'))));
if (args.includes('--check')) { history.alerts = evaluate(history); const pm = prevMedians(history); history.prev_n = pm.prev_n; history.prev_medians = pm.medians; }
const out = readings(history);
console.log(JSON.stringify(out, null, 2));
process.exit(out.alerts.length ? 1 : 0);
