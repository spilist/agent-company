<script lang="ts">
  import { onMount } from 'svelte';
  import { clock as stamped } from './workspace.ts';
  let { endpoint, token }: { endpoint: string; token: string } = $props();
  type Sample = { at: number; view: string; encoding: string; build_ms: number; first_ms: number; raw_bytes: number; encoded_bytes: number };
  type Report = { level: 'unknown' | 'ok' | 'warning' | 'attention'; stale: boolean; trend?: Sample[] };
  let report = $state<Report | null>(null);
  let trend = $state<Sample[] | null>(null);
  let open = $state(false);
  let readAt = $state(0), clock = $state(Date.now()), failed = $state(false);
  const EVERY = 30000, WAIT = 300, SIZE = 1_000_000;
  const LEVELS = { ok: '', unknown: 'Not measured enough yet', warning: 'Close to its limit', attention: 'Over its limit' };
  const before = $derived(!report || report.level === 'unknown' ? '' : `, before that ${(LEVELS[report.level] || 'Within its limit').toLowerCase()}`);
  const said = $derived(failed ? `The last reading failed${before}` : !report ? '' : report.stale || clock - readAt > 3 * EVERY ? `The last reading is old${before}` : LEVELS[report.level]);
  const timed = (s: Sample) => s.view === 'first' && s.encoding !== 'building', sized = (s: Sample) => s.view === 'first' && ['gzip', 'zstd'].includes(s.encoding);
  const slowest = $derived(Math.max(WAIT, ...(trend ?? []).map(s => s.first_ms))), largest = $derived(Math.max(SIZE, ...(trend ?? []).map(s => s.encoded_bytes)));
  const clockOf = (sample: Sample) => stamped(new Date(sample.at * 1000).toISOString());
  async function read(path = '') {
    clock = Date.now();
    if (!token || document.hidden) return;
    try {
      const response = await fetch(`${endpoint}/response-performance${path}`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(10000) });
      if (!response.ok) { failed = true; return; }
      const value: Report = await response.json();
      report = value; failed = false; readAt = clock = Date.now();
      if (value.trend) trend = value.trend;
    } catch { failed = true; }
  }
  function toggle(event: Event) {
    open = (event.currentTarget as HTMLDetailsElement).open;
    if (open) void read('/trend');
  }
  onMount(() => { void read(); const timer = setInterval(() => void read(), EVERY); return () => clearInterval(timer); });
</script>
{#if said}
  <details class="board-row" ontoggle={toggle}>
    <summary><b>Board speed</b><span>{said}</span></summary>
    {#if open && trend?.length}
      <table>
        <thead><tr><th>Reading</th><th>Page</th><th colspan="2">Until the headers are ready, limit {WAIT} ms on the phone page</th><th>In the server</th><th colspan="2">Size sent, limit 1 MB compressed on the phone page</th></tr></thead>
        <tbody>{#each trend.toReversed() as sample}
          <tr><td><time datetime={new Date(sample.at * 1000).toISOString()}>{clockOf(sample)}</time></td><td>{sample.view === 'first' ? 'Phone' : 'Board'}</td>
            {@render bar(sample.first_ms, timed(sample) ? WAIT : 0, slowest, `${sample.first_ms.toLocaleString()} ms`)}<td class="value">{sample.build_ms.toLocaleString()} ms</td>
            {#if sample.encoded_bytes}{@render bar(sample.encoded_bytes, sized(sample) ? SIZE : 0, largest, `${(sample.encoded_bytes / SIZE).toFixed(2)} MB${sample.encoding === 'identity' ? ' uncompressed' : ''}`)}{:else}<td class="value">not ready</td><td></td>{/if}</tr>
        {/each}</tbody>
      </table>
    {:else if open && trend}<p>No reading has finished yet.</p>{/if}
  </details>
{/if}

{#snippet bar(value: number, limit: number, most: number, text: string)}
  <td class="value" class:over={!!limit && value > limit}>{text}</td><td class="bar"><svg width="160" height="10" aria-hidden="true"><rect class:over={!!limit && value > limit} y="2" width={Math.max(1, value / most * 160)} height="6" />{#if limit}<path d={`M${limit / most * 160} 0v10`} />{/if}</svg></td>
{/snippet}

<style>
  table { border-spacing: 0; margin-bottom: var(--g4); font-variant-numeric: tabular-nums; }
  th { font-weight: 400; text-align: left; }
  th, td { padding: var(--g0) var(--g8) var(--g0) 0; }
  .value { padding-right: var(--g3); text-align: right; white-space: nowrap; }
  td.over { color: var(--fg); font-weight: 600; }
  rect { fill: var(--dim); }
  rect.over { fill: var(--fg); }
  path { stroke: var(--fg); }
  td { white-space: nowrap; }
  @container stage (max-width: 700px) { table { display: block; overflow-x: auto; } .bar svg { display: none; } .bar { padding: 0; } th, td { padding-right: var(--g3); } }
</style>
