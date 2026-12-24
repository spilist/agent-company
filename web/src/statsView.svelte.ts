import type { Stats } from './workspace.ts';

/** How often the stats view is read while Links is shown; the server keeps one answer per minute, so most reads end in 304. */
const pollMs = 3000;

/**
 * The statistics follow the clock as well as the store: an open wait grows and a closed one leaves the seven-day window.
 */
export function clockedStats(source: () => { endpoint: string; token: string; actor: string }) {
  let held = $state<{ actor: string; token: string; stats: Stats } | null>(null);
  let misses = $state(0), tag = '', reading: AbortController | undefined;
  async function read() {
    const { endpoint, token, actor } = source();
    if (!token || reading || document.hidden) return;
    const controller = new AbortController(); reading = controller;
    try {
      // A tag names the answer held for this key and reader; another key starts from a full answer.
      const known = held?.token === token && held.actor === actor ? tag : '';
      const response = await fetch(`${endpoint}/state`, { headers: { 'AC-View': 'stats', Authorization: `Bearer ${token}`, ...(known ? { 'If-None-Match': known } : {}) }, signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10000)]) });
      if (response.status !== 200) { misses = response.status === 304 ? 0 : misses + 1; return; }
      const answer = await response.json();
      if (controller.signal.aborted || !answer?.stats) return;
      held = { actor, token, stats: answer.stats }; tag = response.headers.get('ETag') ?? ''; misses = 0;
    } catch { if (!controller.signal.aborted) misses++; }
    finally { if (reading === controller) reading = undefined; }
  }
  return {
    get missed() { return misses > (held ? 1 : 0); },
    get stats() {
      const { token, actor } = source();
      return held?.actor === actor && held.token === token ? held.stats : undefined;
    },
    /** Reads at once and then on every tick until the returned stop runs. */
    start() {
      void read();
      const timer = setInterval(() => void read(), pollMs);
      return () => { clearInterval(timer); reading?.abort(); };
    },
  };
}
