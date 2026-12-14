<script lang="ts">
  let { root, token }: { root: string; token: string } = $props();
  type Group = {
    role: string; cli: string; provider: string; model: string; at: number; partial: boolean;
    input: number | null; read: number | null; write: number | null; output: number | null; noncached: number | null;
  };
  type Week = {
    provider: string; number: number; start: number; at: number; reset: number | null;
    used: number; delta: number | null; stale: boolean;
  };
  type Report = { since: number; at: number; groups: Group[]; weekly: Week[]; coverage: Record<string, [number, number, number]> };
  let hours = $state(24);
  let reload = $state(0);
  let report = $state<Report>();
  let failed = $state(false);
  const stamp = (at: number) => new Date(at).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  const number = (v: number | null) => v?.toLocaleString() ?? '—';
  const sum = (groups: Group[]) => groups.some(g => g.noncached !== null || g.output !== null)
    ? number(groups.reduce((n, g) => n + (g.noncached ?? 0) + (g.output ?? 0), 0)) : '—';
  $effect(() => {
    void reload;
    const controller = new AbortController();
    report = undefined;
    failed = false;
    fetch(root.replace(/\/$/, '') + '/api/usage?hours=' + hours, {
      headers: { Authorization: 'Bearer ' + token }, signal: controller.signal
    }).then(async r => {
      if (!r.ok) throw new Error();
      const value = await r.json();
      if (!controller.signal.aborted) report = value;
    }).catch(() => { if (!controller.signal.aborted) failed = true; });
    return () => controller.abort();
  });
</script>

<section aria-label="Usage breakdown">
  <div class="controls">
    {#each [1, 24, 168] as span}
      <button aria-pressed={hours === span} onclick={() => hours = span}>{span === 168 ? '7d' : span + 'h'}</button>
    {/each}
    <button onclick={() => reload++}>Refresh</button>
  </div>
  {#if failed}Usage unavailable.
  {:else if !report}Reading local usage…
  {:else}
    <small>{stamp(report.since)} – {stamp(report.at)}</small>
    <h3>{sum(report.groups)} observed tokens</h3>
    Local AC sessions only. Includes cache writes and output. Cache reads excluded. Remote usage unobserved.
    {#each ['main', 'worker', 'subagent', 'unknown'] as role}
      {@const groups = report.groups.filter(g => g.role === role)}
      {#if groups.length || role !== 'unknown'}
        <div class="total"><strong>{role}</strong><strong>{sum(groups)}</strong></div>
        {#each groups as g}
          <div>{g.cli} · {g.provider} / {g.model}</div>
          <small>Input {number(g.input)} · Output {number(g.output)}<br />
            Cache read {number(g.read)} · Write {number(g.write)}<br />
            {stamp(g.at)}{g.partial ? ' · Partial' : ''}</small>
        {/each}
      {/if}
    {/each}
    <h3>Weekly account use</h3>
    Includes activity outside AC. Change since the first reading in the same reset window.
    {#each report.weekly as w}
      <div class="total"><strong>{w.provider} #{w.number}</strong>{number(w.used)}% · {w.delta === null ? '—' : (w.delta > 0 ? '+' : '') + number(w.delta) + ' pp'}</div>
      <small>{w.stale ? 'Stale · ' : ''}{w.delta !== null ? stamp(w.start) + ' – ' : ''}{stamp(w.at)}<br />Resets {w.reset ? stamp(w.reset) : '—'}</small>
    {:else}<div>No weekly readings.</div>{/each}
    <h3>Local coverage</h3>
    <small>— means unobserved. Totals include known amounts only. Registered sessions and discovered children, including finished work.</small>
    {#each Object.entries(report.coverage) as [cli, [all, missing, partial]]}
      <div>{cli} · {all} sources · {missing} unavailable · {partial} partial</div>
    {/each}
  {/if}
</section>

<style>
  section { font-size: var(--fs-body); line-height: 1.5; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  h3 { font-size: inherit; margin: var(--g3) 0 var(--g1); }
  small { display: block; color: var(--dim); margin-bottom: var(--g2); }
  .total, .controls { display: flex; align-items: center; justify-content: space-between; gap: var(--g1); border-top: 1px solid var(--line); padding-block: var(--g1); }
  strong { text-transform: capitalize; }
  button { min-height: var(--tap); padding-inline: var(--g2); }
  button[aria-pressed='true'] { background: var(--fg); color: var(--bg); }
</style>
