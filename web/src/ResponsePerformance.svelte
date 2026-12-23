<script lang="ts">
  import { onMount } from 'svelte';
  let { endpoint, token }: { endpoint: string; token: string } = $props();
  type Sample = { at: number; view: string; encoding: string; build_ms: number; first_ms: number; raw_bytes: number; encoded_bytes: number };
  type Report = { level: 'unknown' | 'ok' | 'warning' | 'attention'; stale: boolean; trend?: Sample[] };
  let report = $state<Report | null>(null);
  let trend = $state<Sample[] | null>(null);
  let open = $state(false);
  let readAt = $state(0), clock = $state(Date.now()), failed = $state(false);
  const EVERY = 30000;
  const words = { attention: 'Over budget', warning: 'Approaching budget', ok: 'Within budget', unknown: 'Not yet confirmed' };
  const lapsed = $derived(!!report && (failed || clock - readAt > 3 * EVERY));
  const label = $derived(!report ? (failed ? 'Not confirmed · the reading failed' : words.unknown) : lapsed ? `Not confirmed · ${failed ? 'the last reading failed' : 'the last reading is old'}${report.level === 'unknown' ? '' : `, before that ${words[report.level].toLowerCase()}`}` : words[report.level]);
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
<details class="performance" class:elevated={report?.level === 'warning' || report?.level === 'attention'} ontoggle={toggle}>
  <summary>Board performance · {label}{report?.stale && !lapsed ? ' · last reading is stale' : ''}</summary>
  <p>First response budget: server headers ready within 300 ms; first and board responses: 1 MB gzip. Two separate readings confirm a change; server time excludes network travel. The trend, read when opened, keeps the latest reading per day, view and encoding.</p>
  {#if open && trend?.length}
    <ol reversed>
      {#each [...trend].reverse() as sample}
        <li><time datetime={new Date(sample.at * 1000).toISOString()}>{new Date(sample.at * 1000).toLocaleString()}</time> · {sample.view} · {sample.first_ms} ms server headers ready · {sample.build_ms} ms waited in the server · {sample.raw_bytes.toLocaleString()} bytes uncompressed · {sample.encoded_bytes.toLocaleString()} bytes {sample.encoding}</li>
      {/each}
    </ol>
  {:else if open && trend}<p>No completed response measurements yet.</p>{/if}
</details>
<style>
  .performance { margin: 0 0 var(--g2); padding: var(--g1) var(--g2); border: 1px solid var(--dim); font-size: var(--fs-ui); }
  .elevated { border-color: var(--err); }
  summary { cursor: pointer; font-weight: 600; }
  ol { padding-left: var(--g4); overflow-wrap: anywhere; }
</style>
