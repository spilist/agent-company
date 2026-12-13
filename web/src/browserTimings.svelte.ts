import { getContext, setContext, untrack } from 'svelte';

type Metric = 'board' | 'comment';
type Sample = [number, number];
type History = Record<Metric, Sample[]>;
const week = 7 * 86400000;
const limit = 20;

function recent(rows: Sample[], now = Date.now()) {
  return rows.filter(row => Array.isArray(row) && row.length === 2 && row.every(Number.isSafeInteger)
    && row[0] > now - week && row[0] <= now && row[1] >= 0).slice(-limit);
}

class BrowserTimings {
  samples = $state.raw<History>({ board: [], comment: [] });
  memoryOnly = $state(false);
  skipped = $state('');
  unsupported = $state(false);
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
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        const saved = JSON.parse(raw);
        const rows = { board: recent(saved.board), comment: recent(saved.comment) };
        this.samples = rows;
        if (raw !== JSON.stringify(rows)) this.persist();
      }
    } catch { this.memoryOnly = true; }
    if (this.opening) {
      this.opening = false;
      this.measure('board', 0);
    }
  }

  prune(saving = false) {
    const { board, comment } = this.samples;
    const rows = { board: recent(board), comment: recent(comment) };
    if (!saving && board.length === rows.board.length && comment.length === rows.comment.length) return;
    this.samples = rows;
    if (!this.memoryOnly) this.persist();
  }

  private invalidate() {
    this.generation++;
    this.editing = false;
    this.flush();
  }

  private flush() {
    if (this.save === undefined) return;
    clearTimeout(this.save);
    this.save = undefined;
    this.prune(true);
  }

  private persist() {
    try { localStorage.setItem(this.key, JSON.stringify(this.samples)); }
    catch { this.memoryOnly = true; }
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
      const rows = recent([...this.samples[metric], [Date.now(), ms]]);
      this.samples = { ...this.samples, [metric]: rows };
      if (!this.memoryOnly && this.save === undefined) this.save = window.setTimeout(() => this.flush(), 5000);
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
