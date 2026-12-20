<script lang="ts">
  import Machines from './Machines.svelte';
  import Notice from './Notice.svelte';
  import QuotaBar from '../../vendor/overlord/web/src/QuotaBar.svelte';
  import { parseQuotas, type Quotas } from '../../vendor/overlord/web/src/quotas';
  import { isFirst, type First, type Listing, type Workspace } from './workspace.ts';
  export type RailPanelName = 'Tokens' | 'Machines';
  let { data, root, token, open, active, send, whole }: {
    data: First | Workspace; root: string; token: string;
    open: (thread: string) => void; send?: (command: Record<string, unknown>) => Promise<boolean>; active: RailPanelName | undefined; whole?: () => void;
  } = $props();
  const full = $derived(isFirst(data) ? undefined : data);
  let quotas = $state<Quotas | null>(null);
  let usage = $state(false);
  let quotaError = $state('');
  $effect(() => {
    if (!data.overlord) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    async function poll() {
      let delay = 30000;
      try {
        const response = await fetch(`${root.replace(/\/$/, '')}/api/quotas`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(5000) });
        if (response.status === 403) { if (!stopped) { quotas = null; quotaError = 'not connected'; } return; }
        if (!response.ok) throw new Error('unavailable');
        const next = parseQuotas(await response.json());
        if (!stopped) { quotas = next; quotaError = ''; }
        const now = Date.now();
        let at = now + 600_000;
        for (const account of next.accounts) for (const w of account.windows) {
          if (w.resetsAt === null || w.resetsAt <= 0) continue;
          const ms = w.resetsAt * 1000;
          if (ms <= now) { at = Math.min(at, now + 60_000); } else at = Math.min(at, ms + 5000);
        }
        delay = Math.max(5000, at - now);
      } catch { if (!stopped) { quotaError = 'not connected'; } delay = 15000; }
      if (!stopped) timer = setTimeout(() => void poll(), delay);
    }
    void poll();
    return () => { stopped = true; if (timer) clearTimeout(timer); };
  });
  let quotaNow = $state(Date.now());
  $effect(() => {
    if (!data.overlord || !quotas) return;
    quotaNow = Date.now();
    const clock = setInterval(() => { quotaNow = Date.now(); }, 30_000);
    return () => clearInterval(clock);
  });
</script>

{#snippet tokens()}
  {#if quotas && (quotas.accounts.length || quotas.sharedAccounts.length)}
    {#if quotaError}<Notice id="sidebar-quota-error" class="refresh tokens-line">Tokens stale · refresh failed</Notice>{/if}
    <QuotaBar showOtherLimits snapshots={[quotas]} now={quotaNow} columns="min(35%, var(--width-quota-label)) repeat(4, minmax(0, 1fr))" />
  {:else if data.overlord}
    {#if quotaError}<Notice id="sidebar-quota-error" class="refresh tokens-line">Tokens: {quotas || quotaError ? 'not connected' : '…'}</Notice>
    {:else}<p>Tokens: {quotas ? 'not connected' : '…'}</p>{/if}
  {/if}
  {#if data.actor === 'commander'}
    <details bind:open={usage} ontoggle={e => { if (e.currentTarget.open && !full) whole?.(); }}>
      <summary>AC usage &amp; weekly change</summary>
      {#if usage}
        {#await import('./Usage.svelte') then module}
          <module.default {root} {token} {data} />
        {:catch}<Notice id="usage-unavailable" class="tokens-line">Usage unavailable.</Notice>{/await}
      {/if}
    </details>
  {/if}
{/snippet}

<div id="RailPanel" class="rail-row rail-panel" hidden={!active}>
  {#if data.overlord || data.actor === 'commander'}
    <div class="display tokens" hidden={active !== 'Tokens'}><Notice id="sidebar-tokens" tag="div">{@render tokens()}</Notice></div>
  {/if}
  {#if data.seat?.machines}
    <div class="display" hidden={active !== 'Machines'}><Machines {data} {full} {send} {whole} {open} reach={`${root.replace(/\/$/, '')}/api/reach`} {token} /></div>
  {/if}
</div>

<style>
  .rail-panel { flex: none; min-width: 0; background: var(--bg); border-bottom: 1px solid var(--line-strong); padding-top: var(--space-inset-top); max-height: min(40dvh, 420px); overflow: auto; }
  .rail-panel[hidden], .display[hidden] { display: none; }
  .display { max-height: 100%; overflow: auto; margin: 0; padding: 0; border-bottom: 1px solid var(--line); }
  .tokens details { padding: var(--g2) var(--g3); }
  .tokens summary { cursor: pointer; line-height: 20px; }
  .tokens p { margin: 0; padding: var(--g2) var(--g4); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); }
  .tokens :global(.tokens-line) { margin: 0; padding: var(--g2) var(--g4); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); }
  .tokens :global(.refresh), .tokens :global(.stale .name) { color: var(--err); }
  .tokens :global(.stale .label)::after { content: 'stale'; font-size: var(--fs-tag); color: var(--err); }
  .tokens :global(.label), .tokens :global(.window) { padding-right: 0; }
  .tokens :global(.window:has([aria-label="0% remaining"])) { color: var(--err); opacity: 1; font-weight: 700; }
  .rail-panel :global(.quotas), .rail-panel :global(.machines) { padding-inline: var(--g4); }
  @media (max-width: 650px) {
    .rail-panel { max-height: min(50dvh, 400px); }
  }

</style>
