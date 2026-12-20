<script lang="ts">
  import Machines from './Machines.svelte';
  import MachineResources from './MachineResources.svelte';
  import Notice from './Notice.svelte';
  import Limits from './Limits.svelte';
  import { resetIn } from '../../vendor/overlord/web/src/quotas';
  import { remainingText } from './remaining';
  import { condition, elapsed, limits } from './limits.ts';
  import { isFirst, type First, type Machine, type Workspace } from './workspace.ts';
  import { poll } from './rail-poll.ts';
  import { surveySeat, type Roster } from './machine-resources.ts';
  let { data, root, token, open, active, whole, dismiss }: {
    data: First | Workspace; root: string; token: string;
    open: (thread: string) => void; active: 'Machines' | undefined; whole?: () => void; dismiss: () => void;
  } = $props();
  const full = $derived(isFirst(data) ? undefined : data);
  const source = $derived(data.actor === 'commander' && data.overlord);
  const accounts = $derived(!!data.overlord || data.actor === 'commander');
  let quotas = $state.raw<ReturnType<typeof limits>>();
  let usage = $state(false);
  let showDecision = $state(false);
  let quotaError = $state('');
  let now = $state(Date.now());
  let roster = $state.raw<Roster>();
  const seat = $derived(surveySeat(data.seat, now, roster));
  const agents = $derived(!!seat?.machines);
  let panel: HTMLDialogElement;
  let header: HTMLElement;
  let top = $state(0);
  let current = $state('');
  let selected: { section: HTMLElement; offset: number } | undefined;
  function refreshTime() { now = Date.now(); }
  function listed(hosts: Roster) { roster = hosts; refreshTime(); }
  $effect(() => {
    if (!active) return;
    selected = undefined;
    panel.showModal();
    panel.scrollTop = 0;
    const observer = new ResizeObserver(readSection);
    observer.observe(panel);
    observer.observe(header);
    return () => { observer.disconnect(); panel.close(); };
  });
  $effect(() => {
    roster = undefined;
    quotas = undefined;
    quotaError = '';
    usage = false;
    showDecision = false;
    if (!active) return;
    if (!source) {
      refreshTime();
      const timer = setInterval(() => { if (!document.hidden) refreshTime(); }, 15_000);
      document.addEventListener('visibilitychange', refreshTime);
      return () => { clearInterval(timer); document.removeEventListener('visibilitychange', refreshTime); };
    }
    return poll(root, token, 'quotas', limits, next => {
      refreshTime();
      quotas = next;
      quotaError = '';
    }, denied => {
      refreshTime();
      if (denied) quotas = undefined;
      quotaError = denied ? 'Commander access required' : 'Account limits stale · refresh failed';
    }, refreshTime);
  });
  function readSection() {
    const edge = header.getBoundingClientRect();
    top = Math.ceil(edge.height);
    const sections = [...panel.querySelectorAll<HTMLElement>('[data-navigation]')];
    if (selected && (Math.abs(selected.offset - panel.scrollTop) > 1 || !sections.includes(selected.section))) selected = undefined;
    const end = panel.scrollTop && panel.scrollHeight - panel.clientHeight <= panel.scrollTop + 1;
    const active = selected?.section ?? (end ? sections.at(-1) : sections.findLast(s => s.getBoundingClientRect().top <= edge.bottom + 2));
    current = (active ?? sections[0])?.dataset.navigation ?? '';
  }
  function jump(row?: HTMLElement | null) {
    if (!row) return;
    row.focus({ preventScroll: true });
    row.scrollIntoView({ block: 'start', behavior: 'instant' });
    const section = row.closest<HTMLElement>('[data-navigation]');
    if (section) selected = { section, offset: panel.scrollTop };
    readSection();
  }
  function showLimits(index: number) {
    jump(panel.querySelectorAll<HTMLElement>('.quota')[index]);
  }
</script>

{#snippet summary(cli: string)}
  {@const readings = quotas?.accounts.filter(a => a.cli === cli).sort((a, b) => Number(!!condition(a, now, false)) - Number(!!condition(b, now, false)) || b.updatedAt - a.updatedAt) ?? []}
  {@const latest = readings[0]}
  {#if latest}
    {@const issue = condition(latest, now, !!quotaError)}
    {@const low = latest.windows.toSorted((a, b) => a.remaining - b.remaining)[0]}
    {@const more = readings.slice(1)}
    <Notice id="account-reading" tag="span"><button class="brief" class:expired={!!issue || !!latest.error}
      onclick={() => showLimits(latest.index)} title="Latest account · lowest remaining window · see all limits">
      {#if latest.error === 'Conflicting local readings'}Conflicting readings{:else if issue}{issue}{:else if low}
        <span>{low.label} · <strong>{remainingText(low.remaining)}% left</strong></span>
        <span>{low.resetsAt ? 'Reset in ' + resetIn(low.resetsAt, now) : 'Reset unknown'}</span>
      {/if}
      <span>{latest.shared ? 'Shared' : 'Local'} · {latest.updatedAt && latest.updatedAt <= now ? Math.floor((now - latest.updatedAt) / 60000) + 'm ago' : 'check time'}</span>
      {#if latest.error && latest.error !== 'Conflicting local readings'}<span>{latest.error}</span>{/if}
      {#if more.length}<span class:expired={more.some(a => a.error || condition(a, now, false))}>+{more.length} {more.some(a => a.error || condition(a, now, false)) ? '· check' : 'accounts'}</span>{/if}
    </button></Notice>
  {:else if quotas}
    <span class="sample">{cli === 'pi' ? 'OpenGateway · ' : ''}No reading</span>
  {/if}
{/snippet}

{#snippet evidence(m: Machine, cli: string)}
  {@const agent = m.agents.find(a => a.name === cli)}
  {@const sample = quotas?.surveys.find(s => s.host === m.host && s.cli === cli && s.checked === m.checked_at)}
  {#if sample}
    {@const stale = quotaError || agent?.availability === 'Quota expired' || !sample.fresh || !m.fresh || elapsed(sample.at, now) || elapsed(sample.checked, now) || (sample.reset && sample.reset <= now)}
    <span class="sample" class:expired={!!stale} title={'Survey · ' + new Date(sample.at).toLocaleString()}>
      {stale ? 'Stale' : sample.positive ? 'OK' : 'Limit'} {new Date(sample.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false })}
    </span>
  {:else if agent?.availability === 'Fit' || (agent?.quota_basis && agent.availability === 'Quota expired')}
    <span class="sample">Unconfirmed</span>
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

{#snippet link(label: string)}
  <button type="button" aria-current={current === label ? 'location' : undefined}
    onclick={() => jump(panel.querySelector<HTMLElement>('[data-navigation="' + label + '"]'))}>{label}</button>
{/snippet}

<dialog bind:this={panel} id="RailPanel" class="rail-panel" aria-labelledby="machines-title"
  style:scroll-padding-top={top + 'px'} oncancel={dismiss} onscroll={readSection}>
  <header bind:this={header}>
    <h1 id="machines-title">Machines</h1>
    <nav aria-label="Machine sections">
      {#if source}{@render link('Resources')}{/if}
      {#if agents}{@render link('Agents')}{/if}
      {#if accounts}{@render link('Account limits')}{/if}
    </nav>
    <button class="close" type="button" aria-label="Close machines" onclick={dismiss}>
      <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><path fill="none" d="M4 4L16 16M16 4L4 16" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" /></svg>
    </button>
  </header>
  {#if active}
    {#if source}
      <section data-navigation="Resources" tabindex="-1">
        {#key source}
          <MachineResources {root} {token} {seat} roster={listed} />
        {/key}
      </section>
    {/if}
    {#if agents}
      <section data-navigation="Agents" tabindex="-1">
        <div class="guide">
          <h2>Agents</h2>
          {#if source}<p>Quota shows the account’s lowest remaining percentage. OK means this machine had quota at the time shown.</p>{/if}
        </div>
        {#if data.actor === 'commander' && seat?.reason}
          <details class="decision" bind:open={showDecision}>
            <summary>Last automatic start check</summary>
            {#if showDecision}<p>{seat.reason}</p>{/if}
          </details>
        {/if}
        <Machines summary={source ? summary : undefined} evidence={source ? evidence : undefined}
          data={{ ...data, seat }} {open} reach={root.replace(/\/$/, '') + '/api/reach'} {token} />
      </section>
    {/if}
    {#if accounts}
      <section data-navigation="Account limits" class="tokens" tabindex="-1">
        <h2>Account limits</h2>
        <Notice id="sidebar-tokens" tag="div">{@render tokens()}</Notice>
      </section>
    {/if}
  {/if}
</dialog>

<style>
  .rail-panel {
    display: block; margin: auto; padding: 0 0 var(--space-dock);
    width: var(--width-overview); max-width: 100vw;
    height: min(90dvh, 100%); max-height: 100dvh; overflow: auto; overscroll-behavior: contain;
    background: var(--bg); color: var(--fg); border: 1px solid var(--line-strong);
    border-radius: var(--r-l); box-shadow: var(--popover-shadow);
  }
  .rail-panel:not([open]) { display: none; }
  .rail-panel::backdrop { background: var(--page); opacity: .75; }
  header, section { padding-inline: var(--g9); }
  header {
    position: sticky; top: 0; z-index: 3;
    display: grid; grid-template-columns: auto 1fr auto; align-items: center;
    column-gap: var(--g11); background: var(--bg); border-bottom: 1px solid var(--line-strong);
  }
  h1 { margin: 0; font: 700 var(--fs-title)/1.35 var(--sans); }
  .close { display: grid; place-content: center; padding: 0; width: var(--tap); min-height: var(--tap); margin-right: calc(-1 * var(--g4)); background: transparent; }
  nav { display: flex; flex-wrap: wrap; min-width: 0; gap: 0 var(--g8); }
  nav button { background: transparent; color: var(--fg-muted); font-weight: 550; min-height: var(--tap); padding: var(--g6) 0; border-radius: 0; }
  nav button[aria-current] { color: var(--fg); box-shadow: inset 0 -2px var(--work); }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) {
    .close:hover { background: var(--surface); }
    nav button:hover { color: var(--fg); }
  }
  section { padding-block: var(--g9); }
  section + section { border-top: 1px solid var(--line); }
  section:focus { outline: none; }
  h2 { margin: 0 0 var(--g5); font: 650 var(--fs-title)/1.4 var(--sans); }
  .guide { display: flex; align-items: baseline; flex-wrap: wrap; column-gap: var(--g7); margin-bottom: var(--g5); }
  .guide h2, .guide p { margin: 0; }
  .guide p { font-size: var(--fs-ui); color: var(--fg-muted); }
  .decision { font-size: var(--fs-ui); color: var(--fg-muted); }
  .decision p { margin: 0 0 var(--g5); overflow-wrap: anywhere; }
  .tokens details { margin-top: var(--g5); }
  .tokens summary, .decision summary { cursor: pointer; min-height: var(--tap); padding-block: var(--g5); }
  .tokens p, .tokens :global(.tokens-line) { margin: 0; padding-block: var(--g2); font-size: var(--fs-body); color: var(--fg-muted); }
  .tokens :global(.refresh), .expired, .brief.expired { color: var(--err); }
  .brief { display: grid; width: 100%; overflow-wrap: anywhere; min-height: var(--tap); align-content: center; background: transparent; color: var(--fg); padding: 0; text-align: left; cursor: pointer; }
  .brief, .sample { font: inherit; font-size: var(--fs-ui); font-variant-numeric: tabular-nums; }
  @media (max-width: 920px), (max-height: 540px) {
    header, section { padding-inline: var(--space-overview-start) var(--space-overview-end); }
    .rail-panel { width: 100vw; height: 100dvh; border: 0; border-radius: 0; }
    header { padding-top: var(--space-inset-top); }
    section { padding-block: var(--g7); }
  }
  @media (max-width: 650px) {
    header { grid-template-columns: 1fr auto; column-gap: var(--g3); }
    .close { grid-area: 1 / 2; }
    nav { grid-column: 1 / -1; justify-content: space-between; gap: 0 var(--g3); }
    nav button { padding-block: var(--g2); }
  }
</style>
