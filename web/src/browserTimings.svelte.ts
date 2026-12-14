import { getContext, setContext, untrack } from 'svelte';

type Metric = 'board' | 'comment';
type Sample = [number, number];
type History = Record<Metric, Sample[]>;
const week = 7 * 86400000;
const limit = 20;

function recent(rows: Sample[], now = Date.now()) {
  return rows.filter(row => Array.isArray(row) && row.length === 2 && row.every(Number.isSafeInteger)
    && row[0] > now - week && row[0] <= now && row[1] >= 0).sort((a, b) => a[0] - b[0]).slice(-limit);
}

class BrowserTimings {
  samples = $state.raw<History>({ board: [], comment: [] });
  memoryOnly = $state(false);
  skipped = $state('');
  unsupported = $state(false);
  private pending: History = { board: [], comment: [] };
  private key = '';
  private generation = 0;
  private editing = false;
  private save?: number;
  private opening = true;
  private hiddenAt = -1;

  start(rooted: boolean) {
    this.unsupported = typeof requestAnimationFrame !== 'function' || !window.performance?.now;
    if (this.unsupported) return () => this.invalidate();
    const navigation = performance.getEntriesByType?.('navigation')[0] as PerformanceNavigationTiming | undefined;
    if (!rooted || navigation?.type === 'back_forward') this.opening = false;
    else if (!navigation) { this.opening = false; this.skipped = 'Navigation timing unsupported'; }
    const hide = () => {
      this.opening = false;
      this.hiddenAt = performance.now();
      this.skipped = 'Background interval excluded';
      this.invalidate();
    };
    const visibility = () => { if (document.hidden) hide(); };
    if (document.hidden || performance.getEntriesByType?.('visibility-state').some(e => e.name === 'hidden')) hide();
    document.addEventListener('visibilitychange', visibility);
    window.addEventListener('pagehide', hide);
    return () => {
      document.removeEventListener('visibilitychange', visibility);
      window.removeEventListener('pagehide', hide);
      this.invalidate();
    };
  }

  observe(actor: string | undefined, login: boolean) {
    if (login) this.opening = false;
    const key = actor ? 'ac.timings.' + actor : '';
    if (key === this.key) return;
    this.invalidate();
    this.key = key;
    this.samples = { board: [], comment: [] };
    this.memoryOnly = false;
    if (!key) return;
    this.flush();
    if (this.opening) {
      this.opening = false;
      this.measure('board', 0);
    }
  }

  private invalidate() {
    this.generation++;
    this.editing = false;
    if (this.save !== undefined) this.flush();
  }

  flush() {
    if (!this.key) return;
    clearTimeout(this.save);
    this.save = undefined;
    const pending = this.pending;
    this.pending = { board: [], comment: [] };
    if (!this.memoryOnly) {
      try {
        // Only this batch belongs to this tab. The displayed history may predate a peer's save.
        const raw = localStorage.getItem(this.key);
        const saved: History = raw ? JSON.parse(raw) : { board: [], comment: [] };
        this.samples = {
          board: recent([...saved.board, ...pending.board]),
          comment: recent([...saved.comment, ...pending.comment]),
        };
        const next = JSON.stringify(this.samples);
        if (next !== raw && (raw || pending.board.length || pending.comment.length)) localStorage.setItem(this.key, next);
        return;
      } catch { this.memoryOnly = true; }
    }
    const { board, comment } = this.samples;
    this.samples = { board: recent(board), comment: recent(comment) };
  }

  measure(metric: Metric, start?: number, editor?: HTMLTextAreaElement) {
    if (this.unsupported || !this.key || document.hidden || (editor && this.editing)) return;
    const from = start ?? performance.now();
    if (from <= this.hiddenAt) return;
    if (editor) this.editing = true;
    const generation = this.generation;
    requestAnimationFrame(() => requestAnimationFrame(() => {
      if (generation !== this.generation) return;
      if (editor) this.editing = false;
      if (document.hidden || (editor && !editor.isConnected)) return;
      const ms = Math.round(performance.now() - from);
      if (!Number.isFinite(ms) || ms < 0) return;
      const sample: Sample = [Date.now(), ms];
      const rows = recent([...this.samples[metric], sample]);
      this.samples = { ...this.samples, [metric]: rows };
      if (this.memoryOnly) return;
      this.pending[metric] = [...this.pending[metric], sample].slice(-limit);
      if (this.save === undefined) this.save = window.setTimeout(() => this.flush(), 5000);
    }));
  }
}

export function browserTimings() { return getContext<BrowserTimings | undefined>(BrowserTimings); }

export function trackBrowserTimings(actor: () => string | undefined, login: () => boolean) {
  const timings = setContext(BrowserTimings, new BrowserTimings());
  $effect(() => {
    const signingIn = login();
    const current = signingIn ? undefined : actor();
    untrack(() => timings.observe(current, signingIn));
  });
  return timings;
}
