<script lang="ts">
  import { addressOf, placeOf, type Listing } from './workspace.ts';
  import Notice from './Notice.svelte';
  let { root, token, data }: { root: string; token: string; data: Listing } = $props();
  type Group = {
    role: string; owner: string; cli: string; provider: string; model: string; at: number; partial: boolean;
    input: number | null; read: number | null; write: number | null; output: number | null; noncached: number | null;
  };
  type Week = {
    provider: string; number: number; start: number; at: number; reset: number | null;
    used: number; delta: number | null; stale: boolean;
  };
  type Outcome = { task: string; product: string; at: number; counted: boolean; installed: boolean; reviewed: boolean; passed: boolean; rejections: number };
  type ReviewerRun = { id: string; at: number; agent?: string | null; profile?: string | null; model?: string | null; status: string; reason?: string | null; tokens?: { input?: number | null; output?: number | null }; verified?: boolean };
  type Report = { refreshBlocked: boolean; outcomes: Outcome[]; since: number; at: number; groups: Group[]; weekly: Week[]; coverage: Record<string, [number, number, number]>; reviewers?: ReviewerRun[] };
  let hours = $state(24);
  let reload = $state(0);
  let report = $state<Report>();
  let failed = $state(false);
  const stamp = (at: number) => new Date(at).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  const number = (v: number | null) => v?.toLocaleString() ?? '—';
  const amount = (groups: Group[]) => groups.some(g => g.noncached !== null || g.output !== null)
    ? groups.reduce((n, g) => n + (g.noncached ?? 0) + (g.output ?? 0), 0) : null;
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
  {#if failed}<Notice id="usage-unavailable" tag="span">Usage unavailable.</Notice>
  {:else if !report}Reading local usage…
  {:else}
    {@const changes = report.outcomes.filter(o => o.counted).length}
    {@const total = amount(report.groups)}
    <small>{stamp(report.since)} – {stamp(report.at)}</small>
    {#if report.refreshBlocked}
      <Notice id="usage-refresh-blocked" tag="strong">Refresh blocked. Showing saved readings only. New tokens and weekly changes may be missing.</Notice>
    {/if}
    <h3>{number(total)} observed tokens</h3>
    Local AC sessions only. Includes cache writes and output. Cache reads excluded. Remote usage unobserved.
    <details>
      <summary>{report.outcomes.length} accepted · {report.outcomes.filter(o => o.installed).length} installed · {changes} verified product change{changes === 1 ? '' : 's'}</summary>
      {#if changes && total !== null}
        <strong>{number(Math.round(total / changes))} observed tokens per verified change</strong>
      {:else}<Notice id="usage-unavailable-detail" tag="span">Tokens per change unavailable.</Notice>{/if}
      <small>By acceptance date. Work can cross periods. Only distinct consumer-marked changes with a reviewed install and passing gate count. This period ratio cannot assign costs to a product. Post-install regressions unknown.</small>
      {#each report.outcomes as outcome}
        {@const thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === outcome.task)}
        {@const title = data.journal.tasks.find(t => t.id === outcome.task)?.revisions.at(-1)?.title ?? outcome.task}
        <div>{outcome.product} · {stamp(outcome.at)}</div>
        {#if thread}<a href={addressOf(data, root, placeOf(data, thread), thread.id)}>{title}</a>{:else}<Notice id="usage-unavailable-detail" tag="span">{title} · Link unavailable</Notice>{/if}
        <small>{outcome.counted ? 'Verified change' : 'Excluded from ratio'} · {outcome.installed ? 'Installed' : 'Install unconfirmed'} · {outcome.passed ? 'Gate passed' : 'Gate unconfirmed'} · {outcome.reviewed ? 'Reviewed' : 'Review unconfirmed'} · {outcome.rejections} prior rejections</small>
      {/each}
    </details>
    <small>Role at each event's time: main while bound to the main commission, worker while holding a work grant, otherwise unknown. Subagents are totalled separately, by the role of the session at the root of their spawn chain.</small>
    {#each ['main', 'worker', 'subagent', 'unknown'] as role}
      {@const groups = report.groups.filter(g => g.role === role)}
      {#if groups.length || role !== 'unknown'}
        <div class="total"><strong>{role}</strong><strong>{number(amount(groups))}</strong></div>
        {#if role === 'subagent' && groups.length}
          <small>{['main', 'worker', 'unknown'].filter(o => groups.some(g => g.owner === o)).map(o => 'Of ' + o + ' ' + number(amount(groups.filter(g => g.owner === o)))).join(' · ')}</small>
        {/if}
        {#each groups as g}
          <div>{g.cli} · {g.provider} / {g.model}{role === 'subagent' ? ' · of ' + g.owner : ''}</div>
          <small>Input {number(g.input)} · Output {number(g.output)}<br />
            {#if g.partial && g.noncached !== null}Input including writes {number(g.noncached)}<br />{/if}
            Cache read {number(g.read)} · Write {number(g.write)}<br />
            {stamp(g.at)}{g.partial ? ' · Missing fields' : ''}</small>
        {/each}
      {/if}
    {/each}
    <h3>Reviewer runs</h3>
    <small>Non-interactive ac reviewer runs recorded in the local ledger. Failures and reasons are shown.</small>
    {#if report.reviewers?.length}
      {#each report.reviewers.slice(0, 20) as run (run.id)}
        <div class:fail={run.status !== 'succeeded'}>{stamp(run.at)} · {run.agent ?? '?'}{run.profile ? ' (' + run.profile + ')' : ''} / {run.model ?? '?'} · {run.status}{#if run.reason}: {run.reason}{/if}</div>
        <small>{run.id} · input {number(run.tokens?.input ?? null)} · output {number(run.tokens?.output ?? null)}</small>
      {/each}
    {:else}<div>No reviewer runs in this period.</div>{/if}
    <h3>Weekly account use</h3>
    Includes activity outside AC. Change since the first reading in the same reset window.
    {#each report.weekly as w}
      <div class="total"><strong>{w.provider} #{w.number}</strong>{number(w.used)}% · {w.delta === null ? '—' : (w.delta > 0 ? '+' : '') + number(w.delta) + ' pp'}</div>
      <small>{w.stale ? 'Stale · ' : ''}{w.delta !== null ? stamp(w.start) + ' – ' : ''}{stamp(w.at)}<br />Resets {w.reset ? stamp(w.reset) : '—'}</small>
    {:else}<div>No weekly readings.</div>{/each}
    <h3>Local coverage</h3>
    <small>— means unobserved. Totals include known amounts only. Registered sessions and discovered children, including finished work.</small>
    {#each Object.entries(report.coverage) as [cli, [all, missing, partial]]}
      <div data-label>{cli} · {all} source{all === 1 ? '' : 's'} · {missing} unavailable · {partial} incomplete reads</div>
    {/each}
  {/if}
</section>

<style>
  summary { cursor: pointer; font-weight: 600; margin-block: var(--g2); }
  section { font-size: var(--fs-body); line-height: 1.5; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  h3 { font-size: inherit; margin: var(--g3) 0 var(--g1); }
  .fail { color: var(--err); }
  small { display: block; color: var(--dim); margin-bottom: var(--g2); }
  .total, .controls { display: flex; align-items: center; justify-content: space-between; gap: var(--g1); border-top: 1px solid var(--line); padding-block: var(--g1); }
  .total strong { text-transform: capitalize; }
  button { min-height: var(--tap); padding-inline: var(--g2); }
  button[aria-pressed='true'] { background: var(--fg); color: var(--bg); }
</style>
