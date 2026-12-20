<script lang="ts">
  import { onMount } from 'svelte';
  let { endpoint, token }: { endpoint: string; token: string } = $props();
  type Sample = { at: number; view: string; encoding: string; build_ms: number; first_ms: number; raw_bytes: number; encoded_bytes: number };
  type Report = { level: 'unknown' | 'ok' | 'warning' | 'attention'; stale: boolean; trend?: Sample[] };
  let report = $state<Report | null>(null);
  let trend = $state<Sample[] | null>(null);
  let open = $state(false);
  async function read(path = '') {
    if (!token || document.hidden) return;
    try {
      const response = await fetch(`${endpoint}/response-performance${path}`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(10000) });
      if (!response.ok) return;
      const value: Report = await response.json();
      report = value;
      if (value.trend) trend = value.trend;
    } catch { return; }
  }
  function toggle(event: Event) {
    open = (event.currentTarget as HTMLDetailsElement).open;
    if (open) void read('/trend');
  }
  onMount(() => { void read(); const timer = setInterval(() => void read(), 30000); return () => clearInterval(timer); });
</script>
<details class="performance" class:elevated={report?.level === 'warning' || report?.level === 'attention'} ontoggle={toggle}>
  <summary>Board performance · {report?.level === 'attention' ? 'Over budget' : report?.level === 'warning' ? 'Approaching budget' : report?.level === 'ok' ? 'Within budget' : 'Not yet confirmed'}{report?.stale ? ' · last reading is stale' : ''}</summary>
  <p>First response budget: server headers ready within 300 ms; first and board responses: 1 MB gzip. Two separate readings confirm a change; server time excludes network travel. The trend, read when opened, keeps the latest reading per day, view and encoding.</p>
  {#if open && trend?.length}
    <ol reversed>
      {#each [...trend].reverse() as sample}
        <li><time datetime={new Date(sample.at * 1000).toISOString()}>{new Date(sample.at * 1000).toLocaleString()}</time> · {sample.view} · {sample.first_ms} ms server headers ready · {sample.build_ms} ms build · {sample.raw_bytes.toLocaleString()} bytes uncompressed · {sample.encoded_bytes.toLocaleString()} bytes {sample.encoding}</li>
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
