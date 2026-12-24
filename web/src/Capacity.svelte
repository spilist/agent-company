<script lang="ts">
  import type { Snippet } from 'svelte';
  import AgentIcon from '../../vendor/overlord/web/src/AgentIcon.svelte';
  import AgentLabel from '../../vendor/overlord/web/src/AgentLabel.svelte';
  import Pie from '../../vendor/overlord/web/src/Pie.svelte';
  import type { Session } from '../../vendor/overlord/web/src/protocol';
  import { quotaColors, quotaWindow, resetIn, type QuotaWindow } from '../../vendor/overlord/web/src/quotas';
  import { condition, creditError, creditLabel, iso, surveyState, usd, type Account, type Credit, type Limits } from './limits.ts';
  import { activity, load, overloaded, verdict } from './readiness.ts';
  import { parentTitle, type Listing, type Machine, type MachineMember, type MachineWork } from './workspace.ts';
  import Notice from './Notice.svelte';
  let { data, limits, sessions, now, failed = false, open, reach }: { data: Listing; limits?: Limits; sessions?: ReadonlyMap<string, readonly Session[] | null>; now: number; failed?: boolean; open: (thread: string) => void; reach?: Snippet<[Machine]> } = $props();
  type Agent = Machine['agents'][number];

  const machines = $derived(data.seat?.machines ?? []);
  const accounts = $derived(limits?.accounts ?? []);
  const periods = $derived(['5h', '7d', 'month'].filter(p => p !== 'month' || accounts.some(a => a.windows.some(w => w.label === p))));
  const pace = $derived(quotaColors([], now));
  const color = (w: QuotaWindow) => w.remaining === 0 ? 'var(--err)' : pace(w) === 'var(--quota-low)' ? 'var(--quota-low)' : 'var(--fg-muted)';
  const live = (a: Account) => a.windows.filter(w => !w.resetsAt || w.resetsAt * 1000 > now);
  const others = (a: Account) => live(a).filter(w => !periods.includes(w.label) && w.remaining === Math.min(...live(a).map(x => x.remaining)));
  const stamp = (at: number | string) => new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  const ago = (at: number) => resetIn((2 * now - at) / 1000, now) + ' ago';
  const old = (at: number) => resetIn((2 * now - at) / 1000, now) + ' old';
  function trust(a: Account): string {
    const windows = live(a);
    if (!windows.length) return 'no reading';
    if (condition({ ...a, windows }, now, false) === 'Unverified') return a.error ? 'last reading failed' : 'unverified';
    return condition(a, now, failed) ? old(a.updatedAt) : '';
  }
  const note = (a: Account) => [a.banked === null ? '' : a.banked + ' banked', trust(a)].filter(Boolean).join(' · ');
  const icon = (cli: string) => cli === 'opencode' ? 'go' : cli;

  const credits = $derived(machines.flatMap(m => {
    const read = limits?.credits.filter(c => c.host === m.host) ?? [], found = read.find(c => c.checked === m.checked_at) ?? read[0];
    if (!found) return [];
    const credit = { ...found, fresh: found.fresh && m.fresh && found.checked === m.checked_at };
    return [{ credit, label: creditLabel(credit, now, failed), fit: m.agents.some(a => a.name === 'pi' && a.availability === 'Fit') }];
  }));
  const usable = $derived(credits.filter(c => c.fit).toSorted((a, b) => Number(a.label === 'Stale') - Number(b.label === 'Stale')
    || Number(!a.credit.snapshot) - Number(!b.credit.snapshot)
    || b.credit.observedAt - a.credit.observedAt));
  const creditOf = (m: Machine, a: Agent) => a.name !== 'pi' ? undefined : credits.find(c => c.credit.host === m.host)?.label ?? (limits && !failed ? undefined : 'Stale');
  function evidence(m: Machine, a: Agent): string {
    if (a.name === 'pi') return '';
    const read = limits?.surveys.find(s => s.host === m.host && s.cli === a.name && s.checked === m.checked_at);
    if (read) return `Quota here: ${surveyState({ ...read, fresh: read.fresh && m.fresh }, now, failed)}, read ${stamp(read.at)}`;
    return limits && a.availability === 'Fit' ? 'Quota here: unconfirmed' : '';
  }
  const dollars = (micros: number) => '$' + (micros / 1e6).toFixed(Math.abs(micros) < 1e7 ? 2 : 0);

  const observed = (a: Agent) => a.profile || a.last || a.test || a.availability === 'CLI not found by the service';
  const judge = (m: Machine, a: Agent) => verdict(a, creditOf(m, a));
  function starts(m: Machine) {
    const ready: Agent[] = [];
    const blocked = new Map<string, Agent[]>();
    for (const a of m.agents.filter(observed)) {
      const [reason] = judge(m, a);
      if (!reason) ready.push(a);
      else if (reason !== 'not installed') blocked.set(reason, [...blocked.get(reason) ?? [], a]);
    }
    return { ready, blocked };
  }
  const skipped = $derived.by(() => {
    const reasons = machines.filter(m => m.fresh).flatMap(m => { const { ready, blocked } = starts(m); return [...ready.map(() => ''), ...blocked.keys()]; });
    return reasons.length > 0 && reasons.every(r => r === 'skipped in Settings');
  });
  const away = (m: Machine) => {
    const there = sessions?.get(m.host);
    return [there === null ? 'Unavailable' : 'No current check', m.checked_at ? 'last checked ' + ago(m.checked_at) : 'never checked'].join(' · ');
  };
  const origin = (work: MachineWork) => work.seat_start ? 'Automatic' : work.seat_start == null ? 'Start unknown' : '';
  const threadOf = (task: string) => data.threads.find(t => t.target.kind === 'task' && t.target.id === task) ?? data.labels?.threads.find(t => t.task === task) ?? data.labels?.tasks.find(t => t.open && t.id === task);
  const pickup = { off: '', unobserved: 'automatic start unconfirmed: its timer is not observed here, which is not a failure', test_only: 'automatic start tested', in_use: 'automatic start in use' };
  const moves = { portable: 'Can move', fixed: 'Stays in place', unknown: 'Mobility unknown' };
  function about(m: Machine): string {
    const f = m.facts;
    if (!f) return m.checked_at == null ? '' : 'Host facts not reported';
    const power = f.power === 'ac' ? (f.charging ? 'On AC, charging' : 'On AC') : f.power === 'battery' ? 'On battery' : '';
    const role = f.intent === 'ignored' ? 'Declaration ignored (other host or unreadable)' : f.server === true ? 'Server (declared)' : f.server === false ? 'Not a server (declared)' : '';
    return [moves[f.mobility], power, role, m.local ? 'Runs this workspace (observed)' : '', (f.fresh ? 'Observed ' : 'Stale, observed ') + stamp(f.observed_at)].filter(Boolean).join(' · ');
  }
  const kinds = { log: 'turn log', cpu: 'own processes', head: 'commit', turn: 'agent turn' };
  const classes = { running: 'Working', unknown: 'Progress unknown', candidate: 'Stall candidate', recovered: 'Recovered' };
  function progress(m: MachineMember): string {
    if (m.class === 'unknown' && !m.sampled_at) return 'not read yet';
    return `last advanced ${stamp(m.advanced_at)} (${m.kinds.map(k => kinds[k]).join(', ') || 'start of this claim'}) · read ${stamp(m.sampled_at)}`;
  }
  const stalled = (m: Machine) => (m.members ?? []).filter(x => x.class === 'candidate' && x.sortie).length;
  let opened = $state<Record<string, boolean>>({});
</script>

{#snippet task(id: string)}
  {@const thread = threadOf(id)}
  {#if thread}<button class="link" onclick={() => open(thread.id)}>{parentTitle(data, { kind: 'task', id })}</button>{:else}{id}{/if}
{/snippet}

{#snippet left(w: QuotaWindow)}
  <span class="window" title={`${w.remaining}% remaining · resets ${w.resetsAt ? stamp(w.resetsAt * 1000) : 'at an unknown time'}`}>
    <Pie fill={w.remaining} color={color(w)} label={`${w.remaining}% remaining`} /><b class:empty={w.remaining === 0}>{w.remaining > 0 && w.remaining < 1 ? '<1' : Math.floor(w.remaining)}%</b><span class="reset">{resetIn(w.resetsAt, now)}</span>
  </span>
{/snippet}

{#snippet creditFacts(c: Credit, label: string)}
  <p><strong>{c.host}</strong> · {label} · observed {iso(c.observedAt)}</p>
  {#if c.error}<Notice id="pi-credit-issue">{creditError(c.error)}</Notice>
  {:else if c.snapshot}
    {@const s = c.snapshot}
    <p>Balance {usd(s.balanceMicros)} · Credit line {s.creditLimitMicros == null ? 'none' : usd(s.creditLimitMicros)} · Available {usd(s.availableMicros)} · Key {s.keyStatus}{s.suspensionReason ? ', ' + s.suspensionReason : ''}</p>
    {#each s.modelCredits as item}<p>Model credit {usd(item.remainingMicros)} expires {iso(item.expiresAt)}{item.expiresAt <= now ? ' (expired)' : ''}</p>{:else}<p>No model credits</p>{/each}
    {#if s.spendingLimit}
      {@const limit = s.spendingLimit}
      {#each [['Daily', limit.daily], ['Weekly', limit.weekly], ['Monthly', limit.monthly]] as const as [name, w]}
        {#if w}<p>{name} {limit.enforcement} limit: {usd(w.spentMicros)} spent of {usd(w.limitMicros)} · {usd(w.remainingMicros)} remaining · resets {iso(w.resetsAt)}</p>{/if}
      {/each}
      <p>Spend as of {iso(limit.asOf)}</p>
    {:else}<p>No spending limit</p>{/if}
  {/if}
{/snippet}

{#snippet start(m: Machine)}
  {@const { ready, blocked } = starts(m)}
  {#if overloaded(data, m)}<span class="warn">Overloaded, so nothing starts by itself</span>
  {:else}
    {#each ready as a (a.name)}<span class="cli"><AgentLabel agent={a.name} title={`${a.label} can start`} /></span>{:else}<span>Nothing</span>{/each}
    <span class="rest"></span>
    {#each blocked as [reason, clis] (reason)}<span class="blocked">{#each clis as a (a.name)}<AgentIcon agent={icon(a.name)} />{/each}{reason}</span>{/each}
  {/if}
{/snippet}

<div class="capacity"><div class="columns">
  {#if limits}
    <section class:monthly={periods.length > 2} aria-label="Accounts">
      <div class="line heads"><h3>Left · resets</h3>{#each periods as p (p)}<span>{p}</span>{/each}</div>
      {#each accounts as a (a.index)}
        <Notice id="account-reading" tag="div" class="quota line" data-agent={a.cli}>
          <AgentLabel agent={a.cli} title={a.provider} account={accounts.filter(b => b.cli === a.cli).length > 1 ? a.ordinal : undefined} />
          {#each periods as p (p)}{@const w = quotaWindow(a, p, now)}{#if w}{@render left(w)}{:else if live(a).length}<span></span>{/if}{/each}
          <span class="note">{note(a)}</span>
          {#each others(a) as w}<span class="other">{w.label} {@render left(w)}</span>{/each}
        </Notice>
      {/each}
      {#if credits.length}
        {@const best = usable[0]}
        {@const s = best?.credit.snapshot}
        {@const check = usable.filter(c => c !== best && c.label !== 'Active').length}
        <Notice id="account-reading" tag="div" class="quota line" data-agent="pi">
          <AgentLabel agent="pi" title="Pi" />
          <span class="credit">{#if !best}No eligible reading{:else}{#if s}<b class:empty={!['Active', 'Stale'].includes(best.label)}>{dollars(s.availableMicros)}</b> {!['Active', 'Stale'].includes(best.label) ? best.label.toLowerCase() : s.availableMicros === s.balanceMicros ? 'credit' : 'available'}{/if}{credits.length > 1 ? ' · ' + best.credit.host : ''}{/if}</span>
          <span class="note">{!best ? '' : best.label === 'Stale' ? old(best.credit.observedAt) : s ? '' : 'no reading'}{#if check}<span class="warn">{check} to check</span>{/if}</span>
        </Notice>
      {/if}
      {#if !accounts.length && !credits.length}<p>No account readings</p>{/if}
    </section>
  {/if}
  {#if data.seat?.machines}
    <section class="inventory" aria-label="Machines">
      {#if skipped}<p class="verdict">Nothing can start automatically: every CLI is skipped in Settings</p>
      {:else if data.seat.enabled === false}<p class="verdict">Automatic starts are off in Settings</p>{/if}
      {#each machines as m (m.host)}
        {@const doing = sessions && activity(sessions.get(m.host))}
        {@const cpu = load(m)}
        <details class="machine" bind:open={opened[m.host]} data-machine={m.host}>
          <summary class:away={!m.fresh}>
            <strong>{m.host}</strong>
            {#if m.fresh}
              {#if cpu !== undefined}<span class="load" class:warn={overloaded(data, m)} role="img" aria-label={`CPU load ${cpu}%`}>CPU load <svg viewBox="0 0 100 6" preserveAspectRatio="none" aria-hidden="true"><rect class="track" width="100" height="6" /><rect width={Math.min(100, cpu)} height="6" /></svg><b>{cpu}%</b></span>{/if}
              {#if !skipped}<span class="start"><span class="ask">Can start</span>{@render start(m)}</span>{/if}
            {:else}<span class="gone">{away(m)}</span>{/if}
            {#if m.fresh || (doing && sessions?.get(m.host))}<span class="working">{#each doing?.working as w (w.pane)}<AgentIcon agent={icon(w.agent)} />{/each}{doing?.said}{#each doing?.warn as said (said)}<span class="warn">{said}</span>{/each}{#if stalled(m)}<span class="warn">{stalled(m)} stalled?</span>{/if}</span>{/if}
          </summary>
          <div class="facts">
            {#if m.checked_at == null}<p>{m.local ? 'The workspace has no local CLI check. Check the connection to Overlord.' : 'Overlord lists this machine, but the workspace has no CLI survey for it. The operator can import its survey to show availability.'}</p>
            {:else}<p>{m.fresh ? 'Checked' : 'The last check expired or the machine clocks disagree. Checked'} {stamp(m.checked_at)}</p>{/if}
            {#if about(m)}<p>{about(m)}</p>{/if}
            {#each m.agents.filter(observed) as a (a.name)}
              {@const [reason, why] = judge(m, a)}
              <div class="cell" data-cli={a.name}><AgentLabel agent={a.name} title={a.label} /><p><strong>{reason || 'can start'}</strong> · {why}
                {#if a.route}Profile {a.route.profile}, provider {a.route.provider}.{/if}
                {pickup[a.pickup]}
                {#if evidence(m, a)}<span>{evidence(m, a)}</span>{/if}
                {#each [['Last report', a.last], ['Test', a.test]] as const as [label, work]}{#if work}<span>{label} · <time datetime={work.reported_at}>{new Date(work.reported_at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'medium' })}</time>{origin(work) ? ' · ' + origin(work) : ''} · {@render task(work.task)} · {work.report}</span>{/if}{/each}</p></div>
            {/each}
            {#if m.members?.length}<ul aria-label="Members working here">{#each m.members as x (x.slot)}
              <li class:warn={x.class === 'candidate' && x.sortie}><strong>{classes[x.class]}</strong> · slot {x.slot} · {x.agent ?? 'CLI unknown'} · {x.name ?? 'cron turn'} {#if x.task}· {@render task(x.task)}{x.sortie ? '' : ' (no current take)'}{/if} · {progress(x)}</li>
            {/each}</ul>{/if}
            {#if opened[m.host]}{@render reach?.(m)}{/if}
          </div>
        </details>
      {:else}<p>No CLI observations yet. Check the connection to Overlord.</p>{/each}
      {#each data.home?.machines?.slice(machines.length) ?? [] as said (said)}<p class="warn">{said}</p>{/each}
    </section>
  {/if}
  {#if accounts.length || credits.length}
    <details class="exact">
      <summary>Exact values</summary>
      <Notice id="account-reading" tag="div" class="facts">
        {#each accounts as a (a.index)}
          <div class="cell"><AgentLabel agent={a.cli} title={a.provider} account={a.ordinal} /><p>{[...a.windows.map(w => `${w.label} ${w.remaining}%, ${w.resetsAt ? 'resets ' + stamp(w.resetsAt * 1000) : 'reset unknown'}`), ...a.bankedExpiries.map(at => 'banked reset expires ' + (at ? stamp(at * 1000) : 'at an unknown time')), a.error, a.shared ? 'read through another machine' : 'read on this machine', a.updatedAt ? stamp(a.updatedAt) : 'time unknown'].filter(Boolean).join(' · ')}</p></div>
        {/each}
        {#each credits as c (c.credit.host)}{@render creditFacts(c.credit, c.label)}{/each}
      </Notice>
    </details>
  {/if}
</div></div>

<style>
  .capacity { container-type: inline-size; padding: var(--g3) var(--g4); font: var(--fs-ui)/1.5 var(--mono); color: var(--fg-muted); font-variant-numeric: tabular-nums; }
  .columns { display: grid; gap: var(--g3); }
  section { min-width: 0; }
  h3, p, ul { margin: 0; padding: 0; font: inherit; list-style: none; }
  summary { cursor: pointer; min-height: var(--g10); align-content: center; align-items: center; border-radius: var(--r-s); }
  .exact summary { color: var(--dim); }
  .machine summary::before { content: none; }
  .machine summary { position: relative; }
  .machine summary::after { content: '▸'; position: absolute; top: var(--g1); right: var(--g3); color: var(--dim); }
  .machine[open] summary::after { content: '▾'; }
  @media (hover: hover) and (pointer: fine) { summary:hover { background: var(--surface); } }
  @media (any-pointer: coarse) { summary { min-height: var(--tap); } }
  .capacity :global(.line) { display: grid; grid-template-columns: var(--width-capacity-label) repeat(2, minmax(0, 84px)) minmax(72px, 1fr); column-gap: var(--g1); align-items: center; min-height: var(--g9); }
  .monthly :global(.line) { grid-template-columns: var(--width-capacity-label) repeat(3, minmax(0, 84px)) minmax(0, 1fr); }
  .monthly .note:not(:empty) { grid-column: 2 / -1; }
  .heads { color: var(--dim); }
  .window { display: flex; align-items: center; gap: var(--g1); white-space: nowrap; }
  .window b { min-width: var(--width-percent); }
  b, strong { color: var(--fg); font-weight: 600; }
  .reset, .note, .credit, .gone, .ask, .blocked, .working { color: var(--dim); }
  b.empty, .warn { color: var(--err); }
  .note { grid-column: -2; }
  .other { grid-column: 2 / -1; }
  .credit { grid-column: 2 / 4; }
  .monthly .credit { grid-column: 2 / 5; }
  .verdict { padding-block: var(--g0) var(--g2); color: var(--fg); }
  .rest { flex-basis: 100%; }
  .other { display: flex; gap: var(--g3); }
  .machine summary { display: grid; grid-template-columns: var(--width-capacity-label) minmax(0, 1fr); gap: var(--g1) var(--g3); padding: var(--g1) var(--g8) var(--g1) var(--g3); margin-bottom: var(--g1); background: var(--row); }
  .machine strong { overflow-wrap: anywhere; }
  .machine summary > strong { grid-row: span 2; }
  .gone { grid-column: 2 / -1; }
  .start { grid-column: 1 / -1; order: 1; }
  .load { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: var(--g2); color: var(--dim); }
  .load svg { width: 100%; height: 6px; fill: var(--fg-muted); }
  .load.warn svg { fill: var(--err); }
  .load .track { fill: var(--line-strong); }
  .working, .start, .blocked { display: flex; flex-wrap: wrap; align-items: center; gap: var(--g0) var(--g2); }
  .start { column-gap: var(--g5); }
  .capacity :global(.facts) { display: grid; gap: var(--g1); padding: var(--g1) var(--g3) var(--g3); color: var(--fg-muted); font: var(--fs-ui)/1.45 var(--sans); overflow-wrap: anywhere; }
  .capacity :global(.facts p) { margin: 0; }
  .cell { display: grid; grid-template-columns: var(--width-capacity-label) minmax(0, 1fr); align-items: baseline; }
  .cell span { display: block; }
  .link { display: inline; padding: 0; background: none; text-align: start; text-decoration: underline; }
  @container (min-width: 900px) {
    .columns { grid-template-columns: minmax(0, 480px) minmax(0, 1fr); gap: 0 var(--g9); grid-template-rows: auto 1fr; }
    .inventory { grid-area: 1 / 2 / span 2; }
    .monthly .note:not(:empty) { grid-column: -2; }
  }
  @container (min-width: 1320px) {
    .machine summary { grid-template-columns: 180px 190px 170px minmax(0, 1fr); column-gap: var(--g7); }
    .machine summary > strong { grid-row: auto; }
    .working { grid-column: 3; }
    .start { grid-column: 4; }
    .away .gone { grid-column: 2 / 4; }
    .away .working { grid-column: 4; }
  }
</style>
