<script lang="ts">
  import Notice from './Notice.svelte';
  import AgentLabel from '../../vendor/overlord/web/src/AgentLabel.svelte';
  import { bankedText, quotaColors, resetIn } from '../../vendor/overlord/web/src/quotas';
  import { remainingText } from './remaining';
  import { condition, type limits } from './limits.ts';
  let { snapshot, now, failed }: { snapshot: ReturnType<typeof limits>; now: number; failed: boolean } = $props();
  const stamp = (at: number) => at ? new Date(at).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) : 'Time unknown';
  const color = $derived(quotaColors([], now));
</script>

<div class="quotas">
  {#if snapshot.accounts.length}
    <div class="head">
      <span class="account">Account · source</span>
      <div class="columns"><span>Window</span><span>Remaining</span><span>Reset in</span></div>
    </div>
  {/if}
  {#each snapshot.accounts as a}
    {@const stale = condition(a, now, failed)}
    <Notice id="account-reading" tag="div" tabindex="-1" data-agent={a.cli} class={stale ? 'quota stale' : 'quota'}>
      <div class="identity">
        <div class="nameplate">
          <AgentLabel agent={a.cli} title={a.provider} account={a.ordinal} />
          {#if a.ordinal}<strong>#{a.ordinal}</strong>{/if}
        </div>
        <span class="source">{a.shared ? 'Shared' : 'Local'} · {stamp(a.updatedAt)}</span>
      </div>
      <div class="windows">
        {#if stale || a.error}
          <span class="issue">{[a.error, stale].filter(Boolean).join(' · ')}</span>
        {/if}
        {#each a.windows as w}
          {#if !w.resetsAt || w.resetsAt * 1000 > now}
            {@const percent = remainingText(w.remaining)}
            <span class="window" class:empty={w.remaining <= 0} class:other={!['5h','7d','month'].includes(w.label)} title={w.resetsAt ? new Date(w.resetsAt * 1000).toLocaleString() : 'Reset unknown'}>
              <span>{w.label}</span>
              <svg role="img" aria-label={percent + '% remaining'} viewBox="0 0 100 4" preserveAspectRatio="none">
                <rect width="100" height="4" fill="var(--line-strong)" />
                <rect width={w.remaining} height="4" fill={stale ? 'var(--dim)' : color(w)} />
              </svg>
              <strong>{percent}%</strong>
              <span class="reset">{resetIn(w.resetsAt, now)}</span>
            </span>
          {/if}
        {/each}
        {#if a.banked != null}<span>Banked {a.banked} · <span class="banked">{bankedText(a, now)}</span></span>{/if}
      </div>
    </Notice>
  {:else}
    No account readings · {stamp(snapshot.collected)}
  {/each}
</div>

<style>
  .quotas { container-type: inline-size; color: var(--fg-muted); font: var(--fs-ui)/1.45 var(--mono); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .head, .quotas :global(.quota) { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--g2) var(--g7); }
  .head { padding-block: var(--g2); font-weight: 500; border-bottom: 1px solid var(--line-strong); }
  .account { display: none; }
  .quotas :global(.quota) { padding-block: var(--g5); border-bottom: 1px solid var(--line); scroll-margin-block: var(--g5); }
  .quotas :global(.quota:focus) { outline-offset: var(--g0); background: var(--row); }
  .identity, .nameplate { display: flex; gap: var(--g1); align-items: center; }
  .identity { flex-wrap: wrap; justify-content: space-between; }
  .nameplate { color: var(--fg); }
  .nameplate :global(.label) { padding-right: 0; }
  .nameplate :global(.unknown) { font-size: var(--fs-meta); }
  .nameplate :global(.name) { font: 600 var(--fs-body)/1.4 var(--sans); color: var(--fg); white-space: normal; }
  .nameplate :global(.account) { display: none; }
  .source { font: var(--fs-ui)/1.4 var(--sans); }
  .windows { display: grid; gap: var(--g1); }
  .columns, .window { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 2fr) 6ch 8ch; column-gap: var(--g4); align-items: center; }
  .columns span:nth-child(2) { grid-column: 2 / 4; }
  .columns span:not(:first-child), .reset, .window strong { text-align: right; }
  .window { min-height: var(--g8); }
  .window strong { color: var(--fg); font-size: var(--fs-body); }
  .window svg { width: 100%; height: var(--g2); border-radius: var(--r-s); }
  :global(.quota.stale) .window, :global(.quota.stale) .window strong { color: var(--dim); }
  .issue, .window.empty, .window.empty strong { color: var(--err); font-weight: 700; }
  @container (max-width: 320px) {
    .columns, .window { grid-template-columns: minmax(0, 1fr) minmax(0, 1.5fr) 6ch 8ch; }
  }
  @container (min-width: 640px) {
    .head, .quotas :global(.quota) { grid-template-columns: var(--width-note) minmax(0, 1fr); }
    .account { display: block; }
    .identity { flex-direction: column; align-items: flex-start; justify-content: center; }
  }
</style>
