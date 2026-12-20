<script lang="ts">
  import Machines from './Machines.svelte';
  import Notice from './Notice.svelte';
  import Limits from './Limits.svelte';
  import { resetIn } from '../../vendor/overlord/web/src/quotas';
  import { condition, creditError, creditLabel, creditStale, creditSummary, creditFunds, creditUsable, creditWindow, elapsed, iso, limits, usd } from './limits.ts';
  import { isFirst, type First, type Machine, type Workspace } from './workspace.ts';
  export type RailPanelName = 'Tokens' | 'Machines';
  let { data, root, token, open, active, whole }: {
    data: First | Workspace; root: string; token: string;
    open: (thread: string) => void; active: RailPanelName | undefined; whole?: () => void;
  } = $props();
  const full = $derived(isFirst(data) ? undefined : data);
  let quotas = $state<ReturnType<typeof limits>>();
  let usage = $state(false);
  let quotaError = $state('');
  let now = $state(Date.now());
  let panel: HTMLDivElement;
  const source = $derived(data.actor === 'commander' && data.overlord);
  $effect(() => {
    quotas = undefined;
    quotaError = '';
    if (!active) return;
    panel.scrollTop = 0;
    if (!source) return;
    const url = root.replace(/\/$/, '') + '/api/quotas';
    const headers = { Authorization: 'Bearer ' + token };
    let timer: ReturnType<typeof setTimeout>;
    let request: AbortController | undefined;
    function stop() {
      clearTimeout(timer);
      request?.abort();
    }
    async function poll() {
      stop();
      now = Date.now();
      if (document.hidden) return;
      const controller = request = new AbortController();
      const signal = AbortSignal.any([controller.signal, AbortSignal.timeout(5000)]);
      try {
        const response = await fetch(url, { headers, signal, cache: 'no-store' });
        if (controller.signal.aborted) return;
        if (response.status === 401 || response.status === 403) {
          quotas = undefined;
          quotaError = 'Commander access required';
        } else {
          if (!response.ok) throw Error();
          const next = limits(await response.json());
          if (controller.signal.aborted) return;
          quotas = next;
          quotaError = '';
        }
      } catch {
        if (controller.signal.aborted) return;
        quotaError = 'Tokens stale · refresh failed';
      }
      now = Date.now();
      timer = setTimeout(poll, 15000);
    }
    document.addEventListener('visibilitychange', poll);
    void poll();
    return () => { stop(); document.removeEventListener('visibilitychange', poll); };
  });
  function showLimits(index: number) {
    const row = panel.querySelectorAll<HTMLElement>('.quota')[index];
    row?.focus({ preventScroll: true });
    row?.scrollIntoView({ block: 'start' });
  }
  function creditFor(m: Machine, cli: string) {
    const credit = quotas?.credits.find(c => c.host === m.host && c.cli === cli && c.checked === m.checked_at);
    return credit?.fresh && !m.fresh ? { ...credit, fresh: false } : credit;
  }
  const piCredits = $derived((data.seat?.machines ?? []).map(m => creditFor(m, 'pi')).filter(c => c !== undefined));
  function showCredits(host: string, cli: string) {
    const cell = panel.querySelector<HTMLButtonElement>(`[data-credit-cell="${CSS.escape(host + ':' + cli)}"]`);
    cell?.click();
    cell?.focus({ preventScroll: true });
    cell?.scrollIntoView({ block: 'start' });
  }
  function creditStatus(m: Machine, cli: string): [string, string] | undefined {
    if (cli !== 'pi') return undefined;
    const credit = creditFor(m, cli);
    if (!credit && !quotas?.credits.some(c => c.host === m.host && c.cli === cli)) return undefined;
    if (!credit || creditStale(credit, now, !!quotaError)) return ['Credits stale', 'The last OpenGateway credit check is stale. Starts still follow this machine\'s account allowlist.'];
    if (credit.error) return ['Credits failed', 'OpenGateway credit check failed: ' + creditError(credit.error)];
    if (!credit.snapshot) return undefined;
    if (credit.snapshot.keyStatus === 'suspended') return ['Suspended', 'The OpenGateway key is suspended' + (credit.snapshot.suspensionReason === 'insufficient_balance' ? ': insufficient balance.' : '.') + ' Starts still follow this machine\'s account allowlist.'];
    const window = creditWindow(credit, now);
    if (window.state === 'exhausted' && creditLabel(credit, now) === 'Limit reached') return ['Limit reached', 'The OpenGateway key\'s hard ' + window.name + ' spending window is used up until ' + iso(window.resetsAt) + '; calls are rejected although balance remains. Starts still follow this machine\'s account allowlist.'];
    if (window.state === 'unknown' && creditLabel(credit, now) === 'Limit unknown') return ['Limit unknown', 'The key\'s hard ' + window.name + ' spending window was used up and its reset (' + iso(window.resetsAt) + ') has passed; no newer reading shows whether it reopened. Starts still follow this machine\'s account allowlist.'];
    if (!creditUsable(credit, now)) return ['No credit', 'OpenGateway balance and applicable model credits are empty or expired. Starts still follow this machine\'s account allowlist.'];
    return undefined;
  }
  function creditTitle(c: ReturnType<typeof limits>['credits'][number]) {
    if (creditStale(c, now, !!quotaError)) return 'Stale · observed ' + iso(c.observedAt);
    if (c.error) return creditError(c.error) + ' · observed ' + iso(c.observedAt);
    if (!c.snapshot) return 'No reading · observed ' + iso(c.observedAt);
    return 'Balance ' + usd(c.snapshot.balanceMicros) + ' USD · ' + creditLabel(c, now, false) + ' · observed ' + iso(c.observedAt);
  }
</script>

{#snippet summary(cli: string)}
  {#if cli === 'pi' && piCredits.length}
    {@const readings = piCredits.toSorted((a, b) => Number(!!creditStale(a, now, !!quotaError)) - Number(!!creditStale(b, now, !!quotaError)) || b.observedAt - a.observedAt)}
    {@const latest = readings[0]}
    {@const label = creditLabel(latest, now, !!quotaError)}
    {@const issues = readings.filter(c => creditStale(c, now, !!quotaError) || !!c.error || c.snapshot?.keyStatus === 'suspended' || !creditUsable(c, now, !!quotaError))}
    {@const otherIssues = issues.filter(c => c !== latest)}
    <Notice id="account-reading" tag="span"><button class="brief" class:expired={issues.length > 0}
      onclick={() => showCredits(latest.host, latest.cli)} title="Latest machine reading · OpenGateway balance and availability · see all machines">
      {creditSummary(latest, now, !!quotaError)}
      <span>{latest.host} {latest.observedAt <= now ? Math.floor((now - latest.observedAt) / 60000) + 'm ago' : '· check time'}</span>
      {#if latest.error && label !== creditError(latest.error)}<span>{creditError(latest.error)}</span>{/if}
      {#if otherIssues.length}<span>{otherIssues.length} need check</span>{/if}
      {#if readings.length > 1}<span>+{readings.length - 1} machines</span>{/if}
    </button></Notice>
  {:else}
    {@const readings = quotas?.accounts.filter(a => a.cli === cli).sort((a, b) => Number(!!condition(a, now, false)) - Number(!!condition(b, now, false)) || b.updatedAt - a.updatedAt) ?? []}
    {@const latest = readings[0]}
    {#if latest}
      {@const issue = condition(latest, now, !!quotaError)}
      {@const low = latest.windows.toSorted((a, b) => a.remaining - b.remaining)[0]}
      {@const more = readings.slice(1)}
      <Notice id="account-reading" tag="span"><button class="brief" class:expired={!!issue || readings.some(a => a.error || condition(a, now, false))}
        onclick={() => showLimits(latest.index)} title="Latest account · lowest remaining window · see all limits">
        {#if latest.error === 'Conflicting local readings'}Conflicting readings{:else if issue}{issue}{:else if low}{low.remaining}% ↻ {resetIn(low.resetsAt, now)}{/if}
        <span>{latest.shared ? 'Shared' : 'Local'} {latest.updatedAt && latest.updatedAt <= now ? Math.floor((now - latest.updatedAt) / 60000) + 'm ago' : '· check time'}</span>
        {#if latest.error && latest.error !== 'Conflicting local readings'}<span>{latest.error}</span>{/if}
        {#if more.length}<span>+{more.length} {more.some(a => a.error || condition(a, now, false)) ? '· check' : 'accounts'}</span>{/if}
      </button></Notice>
    {:else if quotas}
      <span class="sample">{cli === 'pi' ? 'OpenGateway · ' : ''}No reading</span>
    {/if}
  {/if}
{/snippet}

{#snippet evidence(m: Machine, cli: string)}
  {@const credit = cli === 'pi' ? creditFor(m, cli) : undefined}
  {@const sample = quotas?.surveys.find(s => s.host === m.host && s.cli === cli && s.checked === m.checked_at)}
  {#if credit}
    {@const stale = creditStale(credit, now, !!quotaError)}
    {@const label = stale ? 'Stale' : credit.error ? creditError(credit.error) : credit.snapshot?.keyStatus === 'suspended' ? 'Suspended' : credit.snapshot ? usd(credit.snapshot.balanceMicros) : 'No reading'}
    <span class="sample" class:expired={!!stale || !!credit.error || credit.snapshot?.keyStatus === 'suspended'} title={creditTitle(credit)}>
      {label} {iso(credit.observedAt).slice(11, 16)}Z
    </span>
  {:else if sample}
    {@const stale = quotaError || !sample.fresh || !m.fresh || elapsed(sample.at, now) || elapsed(sample.checked, now) || (sample.reset && sample.reset <= now)}
    <span class="sample" class:expired={!!stale} title={'Survey · ' + new Date(sample.at).toLocaleString()}>
      {stale ? 'Stale' : sample.positive ? 'OK' : 'Limit'} {new Date(sample.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false })}
    </span>
  {:else if quotas && m.agents.find(a => a.name === cli)?.availability === 'Fit'}
    <span class="sample">Unconfirmed</span>
  {/if}
{/snippet}

{#snippet credit(m: Machine, cli: string)}
  {@const c = creditFor(m, cli)}
  {#if c}
    {@const stale = creditStale(c, now, !!quotaError)}
    <div class="credit">
      <p><strong>OpenGateway credits</strong> · {stale ? 'Stale' : creditLabel(c, now, false)} · observed {iso(c.observedAt)}</p>
      {#if c.error}
        <Notice id="pi-credit-issue" class="expired">{creditError(c.error)}</Notice>
      {:else if c.snapshot}
        {@const snapshot = c.snapshot}
        <p>Balance {usd(snapshot.balanceMicros)} USD · Credit line {snapshot.creditLimitMicros == null ? 'none' : usd(snapshot.creditLimitMicros) + ' USD'} · Available {usd(snapshot.availableMicros)} USD</p>
        <p>Key {snapshot.keyStatus}{snapshot.suspensionReason ? ' · ' + snapshot.suspensionReason : ''}</p>
        <p>Applicable model credits: {#if snapshot.modelCredits.length}{#each snapshot.modelCredits as item, index}<span class:expired={item.expiresAt <= now}>{usd(item.remainingMicros)} USD expires {iso(item.expiresAt)}{#if item.expiresAt <= now} (expired){/if}</span>{#if index < snapshot.modelCredits.length - 1} · {/if}{/each}{:else}none{/if}</p>
        {#if snapshot.spendingLimit}
          {@const limit = snapshot.spendingLimit}
          {@const window = creditWindow(c, now)}
          {#if window.state !== 'open' && !stale && snapshot.keyStatus === 'active' && creditFunds(c, now)}<p class="expired" data-credit-window={window.state}>{window.state === 'exhausted' ? 'Hard ' + window.name + ' window reached · calls rejected until ' + iso(window.resetsAt) : 'Hard ' + window.name + ' window was reached; reset ' + iso(window.resetsAt) + ' passed with no newer reading · unknown'}</p>{/if}
          <p>Key spending limit · {limit.enforcement} · spend as of {iso(limit.asOf)}</p>
          {#if limit.daily}<p>Daily: {usd(limit.daily.spentMicros)} spent of {usd(limit.daily.limitMicros)} · {usd(limit.daily.remainingMicros)} remaining · resets {iso(limit.daily.resetsAt)}</p>{/if}
          {#if limit.weekly}<p>Weekly: {usd(limit.weekly.spentMicros)} spent of {usd(limit.weekly.limitMicros)} · {usd(limit.weekly.remainingMicros)} remaining · resets {iso(limit.weekly.resetsAt)}</p>{/if}
          {#if limit.monthly}<p>Monthly: {usd(limit.monthly.spentMicros)} spent of {usd(limit.monthly.limitMicros)} · {usd(limit.monthly.remainingMicros)} remaining · resets {iso(limit.monthly.resetsAt)}</p>{/if}
          {#if !limit.daily && !limit.weekly && !limit.monthly}<p>No spending window set</p>{/if}
        {:else}
          <p>Key spending limit: none</p>
        {/if}
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet tokens()}
  {#if quotaError}<Notice id="sidebar-quota-error" class="refresh tokens-line">{quotaError}</Notice>{/if}
  {#if quotas}
    <Limits snapshot={quotas} {now} failed={!!quotaError} />
  {:else if source && !quotaError}
    <p>Reading limits…</p>
  {:else if data.actor !== 'commander'}
    <p>Account limits require commander access.</p>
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

<div bind:this={panel} id="RailPanel" class="rail-row rail-panel" class:inventory={active === 'Machines' || data.seat?.machines?.some(m => m.agents.some(a => a.last || a.test || (m.fresh && a.profile)))} hidden={!active}>
  {#if data.overlord || data.actor === 'commander'}
    <div class="display tokens"><Notice id="sidebar-tokens" tag="div">{@render tokens()}</Notice></div>
  {/if}
  {#if data.seat?.machines}
    <div class="display">{#if quotas && data.seat.machines.length}<p class="legend">Latest account · machine survey by host</p>{/if}
      <Machines summary={source ? summary : undefined} evidence={source ? evidence : undefined} credit={source ? credit : undefined} statusOverride={source ? creditStatus : undefined} {data} {open} reach={`${root.replace(/\/$/, '')}/api/reach`} {token} /></div>
  {/if}
</div>

<style>
  .rail-panel { display: flex; flex-direction: column; flex: none; min-width: 0; background: var(--bg); border-bottom: 1px solid var(--line-strong); padding-top: var(--space-inset-top); max-height: min(40dvh, 420px); overflow: auto; }
  .rail-panel[hidden] { display: none; }
  .display { flex: none; min-width: 0; margin: 0; padding: 0; border-bottom: 1px solid var(--line); }
  .tokens details { padding: var(--g2) var(--g3); }
  .tokens summary { cursor: pointer; line-height: 20px; }
  .tokens p { margin: 0; padding: var(--g2) var(--g4); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); }
  .tokens :global(.tokens-line) { margin: 0; padding: var(--g2) var(--g4); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); }
  .inventory .tokens { order: 1; }
  .tokens :global(.refresh), .expired, .brief.expired { color: var(--err); }
  .brief { display: grid; width: 100%; overflow-wrap: anywhere; min-height: var(--tap); align-content: center; background: transparent; color: var(--fg); padding: 0; text-align: left; cursor: pointer; }
  .brief, .sample { font-size: var(--fs-tag); }
  .legend { margin: 0; padding: var(--g1) var(--g4); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); }
  .credit { display: grid; gap: var(--g0); overflow-wrap: anywhere; }
  .rail-panel :global(.quotas), .rail-panel :global(.machines) { padding-inline: var(--g4); }
  @media (max-width: 650px) {
    .rail-panel { max-height: min(50dvh, 400px); }
  }

</style>
