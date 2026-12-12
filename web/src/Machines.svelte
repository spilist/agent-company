<script lang="ts">
  import AgentLabel from '../../vendor/overlord/web/src/AgentLabel.svelte';
  import Pie from '../../vendor/overlord/web/src/Pie.svelte';
  import type { Machine, MachineWork, Workspace } from './workspace.ts';
  let { data, open }: { data: Workspace; open: (id: string) => void } = $props();
  type Agent = Machine['agents'][number];
  const pickup = { off: 'Auto off', unobserved: 'Auto unconfirmed', test_only: 'Auto tested', in_use: 'Auto in use' };
  const reason: Record<string, string> = {
    Fit: 'Ready', Skipped: 'Skipped', 'Unreadable configuration': 'Setup error',
    'Disabled, account mismatch or invalid model': 'Check setup',
    'Observer unknown': 'No signal', 'Observer unavailable': 'No monitor',
    'Quota unknown': 'No usage data', 'Quota expired': 'Old usage', 'Quota exhausted': 'At limit'
  };
  const stamp = (at: number | string) => new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  const day = (at: string) => new Date(at).toLocaleDateString(undefined, { month: 'numeric', day: 'numeric' });
  const time = (at: string | number) => new Date(at).toLocaleTimeString(undefined, { hourCycle: 'h23', hour: '2-digit', minute: '2-digit' });
  const serviceMissing = (a: Agent) => a.availability === 'CLI not found by the service';
  const machines: Machine[] = $derived(data.seat?.machines ?? []);
  const rows = $derived([...new Map(machines.flatMap(m => m.agents
    .filter(a => a.last || a.test || serviceMissing(a) || (a.profile && a.profile !== 'missing'))
    .map(a => [a.name, a.label] as const)))]);
  let selected = $state<{ host: string; cli?: string }>();
  const host = $derived(machines.find(m => m.host === selected?.host));
  const cell = (m: Machine, cli: string) => m.agents.find(a => a.name === cli && (a.profile || a.last || a.test || serviceMissing(a)));
  const agent = $derived(host && selected?.cli && rows.some(([cli]) => cli === selected?.cli) ? cell(host, selected.cli) : undefined);
  $effect(() => {
    if (selected && (!host || (selected.cli && !agent))) selected = undefined;
  });

  function status(a: Agent) {
    if (serviceMissing(a)) return a.availability;
    if (!a.profile) return a.availability === 'Stale or clock mismatch' ? 'Stale' : 'Unchecked';
    if (a.profile === 'missing') return 'Missing';
    if (a.profile === 'go_login') return 'No Go usage';
    if (a.profile === 'unverified') return 'Check login';
    return reason[a.availability] ?? a.availability;
  }
</script>

{#snippet report(work: MachineWork, label: string)}
  {@const task = data.journal.tasks.find(t => t.id === work.task)}
  {@const thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === work.task)}
  <div>
    {label} · {stamp(work.reported_at)}{work.seat_start ? ' · Automatic' : work.seat_start == null ? ' · Start unknown' : ''}
    {#if thread}
      <button class="link" title={work.report} onclick={() => open(thread.id)}>{task?.revisions.at(-1)?.title ?? work.task}</button>
    {:else}
      {work.task}
    {/if}
  </div>
{/snippet}

<div class="machines">
  {#if machines.some(m => m.checked_at) || rows.length}
    <div class="grid">
      <table class:many={machines.length > 3} aria-label="Machines and CLIs">
        <thead><tr><th scope="col">{data.seat?.enabled ? 'Auto on locally' : 'Auto off'}</th>
          {#each machines as m (m.host)}
            {@const checked = m.fresh && m.checked_at ? time(m.checked_at) : m.checked_at ? 'Stale' : 'Unchecked'}
            <th scope="col">
              <button aria-pressed={host === m && !selected?.cli} title={m.host + ' · ' + checked}
                aria-label={m.host + ' ' + checked} onclick={() => selected = host === m && !selected?.cli ? undefined : { host: m.host }}>
                <span>{m.host}</span>{#if !m.fresh}<span class="warn">!</span>{/if}
              </button>
            </th>
          {/each}
        </tr></thead>
        <tbody>
          {#each rows as [cli, label] (cli)}
            <tr><th scope="row" aria-label={label}><AgentLabel agent={cli} title={label} /></th>
              {#each machines as m (m.host)}
                {@const a = cell(m, cli)}
                <td>
                  {#if a}
                    {@const state = status(a)}
                    {@const description = [m.host + ' ' + label, state, a.last ? 'Last report ' + stamp(a.last.reported_at) : a.test ? 'Test only' : '', pickup[a.pickup]].filter(Boolean).join(', ')}
                    <button aria-pressed={host === m && agent === a} aria-label={description} title={description}
                      onclick={() => selected = host === m && agent === a ? undefined : { host: m.host, cli }}>
                      {#if state === 'Ready' || state === 'At limit'}
                        <Pie fill={state === 'Ready' ? 100 : 0} color={state === 'Ready' ? 'var(--fg-muted)' : 'var(--err)'} label={state} />
                      {:else if serviceMissing(a)}
                        <b class="warn">!</b>
                      {:else}
                        <b>{state === 'Missing' ? '–' : '?'}</b>
                      {/if}
                      {#if a.last}<time datetime={a.last.reported_at}>{day(a.last.reported_at)}</time>{/if}
                    </button>
                  {/if}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if !rows.length}<p>No current CLI readings to show.</p>{/if}
    {#if host && !selected?.cli}
      {@const missing = host.agents.filter(a => a.profile === 'missing').map(a => a.label)}
      <section aria-label="Machine details">
        <strong>{host.host}</strong> · {host.checked_at ? 'Checked ' + stamp(host.checked_at) : 'Unchecked'}{host.checked_at && !host.fresh ? ' · Stale' : ''}
        {#if !host.local}<div>Automatic starts run on the local machine only.</div>{/if}
        {#if missing.length}<div>Missing from PATH · {missing.join(', ')}</div>{/if}
      </section>
    {:else if host && agent}
      {#key [host.host, agent.name].join('/')}
        <section aria-label="CLI details">
          <details>
            <summary class:warn={serviceMissing(agent)}>{host.host} · {agent.label} {status(agent)}</summary>
            {#if serviceMissing(agent)}<div>Check the service PATH for {agent.name}.</div>
            {:else if agent.profile === 'recognized'}<div>Login found{agent.availability === 'Fit' ? '' : ' · ' + agent.availability}</div>
            {:else if agent.profile === 'go_login'}<div>Signed in to Go · Usage unavailable</div>
            {:else if agent.profile === 'unverified'}<div>Could not verify login</div>
            {:else if agent.profile === 'missing'}<div>CLI missing from PATH</div>{/if}
            {pickup[agent.pickup]}{#if host.checked_at} · Checked {stamp(host.checked_at)}{host.fresh ? '' : ' · Stale'}{/if}
            {#if agent.last}{@render report(agent.last, 'Last report')}{/if}
            {#if agent.test}{@render report(agent.test, 'Test')}{/if}
          </details>
        </section>
      {/key}
    {/if}
  {:else}
    <p>No CLI observations yet.</p>
  {/if}
</div>

<style>
  .machines { padding: var(--g2) var(--g3) var(--g3); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); overflow-wrap: anywhere; }
  .grid { overflow-x: auto; container-type: inline-size; }
  table { width: 100%; table-layout: fixed; border-collapse: collapse; white-space: nowrap; }
  th, td { padding: 0; text-align: left; font-weight: normal; }
  th:first-child { width: var(--width-quota-label); }
  @container (max-width: 278px) { th:not(:first-child) { width: var(--width-machine); } }
  .many th:not(:first-child) { width: var(--width-machine); }
  button, summary { display: flex; align-items: center; min-height: var(--g8); gap: var(--g1); padding: 0; cursor: pointer; }
  button { width: 100%; background: transparent; color: inherit; text-align: left; }
  button span, time { overflow: hidden; text-overflow: ellipsis; }
  time { font-size: var(--fs-ui); }
  button[aria-pressed="true"] { color: var(--fg); box-shadow: inset 0 -2px var(--fg-muted); border-radius: 0; }
  td button, th button { padding-left: var(--g1); }
  th button { padding-right: var(--g0); }
  @media (hover: hover) and (pointer: fine) { button:hover { background: var(--surface-hi); } }
  button:focus-visible { outline-offset: calc(-1 * var(--g0)); }
  b { flex: 0 0 var(--fs-meta); text-align: center; font-size: var(--fs-body); }
  .warn { color: var(--err); }
  section { color: var(--fg-muted); }
  .link { text-decoration: underline; }
  p { margin: 0; }
  @media (any-pointer: coarse) { button, summary { min-height: var(--tap); } }
</style>
