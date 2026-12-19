<script lang="ts">
  import Notice from './Notice.svelte';
  import AgentLabel from '../../vendor/overlord/web/src/AgentLabel.svelte';
  import Pie from '../../vendor/overlord/web/src/Pie.svelte';
  import { bankedText, quotaColors, resetIn } from '../../vendor/overlord/web/src/quotas';
  import { condition, type limits } from './limits.ts';
  let { snapshot, now, failed }: { snapshot: ReturnType<typeof limits>; now: number; failed: boolean } = $props();
  const stamp = (at: number) => at ? new Date(at).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) : 'Time unknown';
  const color = $derived(quotaColors([], now));
</script>

<div class="quotas">
  <div>Account limits · remaining · reset in</div>
  {#each snapshot.accounts as a}
    {@const stale = condition(a, now, failed)}
    <Notice id="account-reading" tag="div" tabindex="-1" data-agent={a.cli} class={stale ? 'quota stale' : 'quota'}>
      <AgentLabel agent={a.cli} title={a.provider} account={a.provider === 'codex' ? a.ordinal : undefined} />
      <span>{#if a.ordinal}#{a.ordinal} · {/if}{a.shared ? 'Shared' : 'Local'} · {stamp(a.updatedAt)}</span>
      {#if stale || a.error}
        <span class="issue">{[a.error, stale].filter(Boolean).join(' · ')}</span>
      {/if}
      <div class="windows">
        {#each a.windows as w}
          {#if !w.resetsAt || w.resetsAt * 1000 > now}
            <span class="window" class:empty={w.remaining === 0} class:other={!['5h','7d','month'].includes(w.label)} title={w.resetsAt ? new Date(w.resetsAt * 1000).toLocaleString() : 'Reset unknown'}>
              {w.label}
              <Pie fill={w.remaining} color={color(w)} label={w.remaining + '% remaining'} />
              {w.remaining}% <span class="reset">{resetIn(w.resetsAt, now)}</span>
            </span>
          {/if}
        {/each}
        {#if a.banked != null}Banked {a.banked} <span class="banked">{bankedText(a, now)}</span>{/if}
      </div>
    </Notice>
  {/each}
  {#if !snapshot.accounts.length}No account readings · {stamp(snapshot.collected)}{/if}
</div>

<style>
  .quotas { padding-block: var(--g2); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); overflow-wrap: anywhere; }
  .quotas :global(.quota) { display: grid; grid-template-columns: var(--width-quota-label) 1fr; padding-block: var(--g0); border-top: 1px solid var(--line); }
  .windows, .issue { grid-column: 1 / -1; }
  .windows { display: flex; flex-wrap: wrap; column-gap: var(--g3); color: var(--fg); }
  .window { display: flex; gap: var(--g1); align-items: baseline; }
  .issue, .empty { color: var(--err); font-weight: 700; }
  :global(.stale) .windows { color: var(--dim); }
</style>
