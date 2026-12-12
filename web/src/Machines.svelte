<script lang="ts">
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
  const day = (at: string) => new Date(at).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
  const time = (at: string | number) => new Date(at).toLocaleTimeString(undefined, { hourCycle: 'h23', hour: '2-digit', minute: '2-digit' });
  const serviceMissing = (a: Agent) => a.availability === 'CLI not found by the service';
  const machines: Machine[] = $derived(data.seat?.machines ?? []);
  const rows = $derived([...new Map(machines.flatMap(m => m.agents
    .filter(a => a.last || a.test || serviceMissing(a) || (a.profile && a.profile !== 'missing'))
    .map(a => [a.name, a.label] as const)))]);
  let selected = $state<{ host: string; cli?: string }>();
  const host = $derived(machines.find(m => m.host === selected?.host));
  const agent = $derived(host?.agents.find(a => a.name === selected?.cli));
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
  <header><strong>Machines and CLIs</strong> <span>{data.seat?.enabled ? 'Auto on locally' : 'Auto off'}</span></header>
  {#if machines.some(m => m.checked_at) || rows.length}
    <div class="grid">
      <table aria-label="Machines and CLIs">
        <thead><tr><th scope="col">CLI</th>
          {#each machines as m (m.host)}
            <th scope="col">
              <button aria-pressed={host === m && !selected?.cli} onclick={() => selected = host === m && !selected?.cli ? undefined : { host: m.host }}>
                {m.host}<span>{m.fresh && m.checked_at ? time(m.checked_at) : m.checked_at ? 'Stale' : 'Unchecked'}</span>
              </button>
            </th>
          {/each}
        </tr></thead>
        <tbody>
          {#each rows as [cli, label] (cli)}
            <tr><th scope="row">{label}</th>
              {#each machines as m (m.host)}
                {@const a = m.agents.find(a => a.name === cli)}
                <td>
                  {#if a && (a.profile || a.last || a.test)}
                    <button aria-pressed={host === m && agent === a}
                      aria-label={[m.host + ' ' + label, status(a), a.last ? 'Last report ' + stamp(a.last.reported_at) : a.test ? 'Test only' : '', pickup[a.pickup]].filter(Boolean).join(', ')}
                      onclick={() => selected = host === m && agent === a ? undefined : { host: m.host, cli }}>
                      <b class:ready={a.availability === 'Fit'}>{status(a)}</b>
                      {#if a.last}
                        <time datetime={a.last.reported_at} title={stamp(a.last.reported_at)}>{day(a.last.reported_at)} {time(a.last.reported_at)}</time>
                      {:else if a.test}<span>Test only</span>{/if}
                      {#if data.seat?.enabled && m.local && a.profile !== 'missing'}<span>{pickup[a.pickup]}</span>{/if}
                    </button>
                  {/if}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p>{rows.length ? 'Times show checks. Dates show last work.' : 'No current CLI readings to show.'}</p>
    {#if host && !selected?.cli}
      {@const missing = host.agents.filter(a => a.profile === 'missing').map(a => a.label)}
      <section aria-label="Machine details">
        <strong>{host.host}</strong> · {host.checked_at ? 'Checked ' + stamp(host.checked_at) : 'Unchecked'}
        {#if !host.local}<div>Automatic starts run on the local machine only.</div>{/if}
        {#if missing.length}<div>Missing from PATH · {missing.join(', ')}</div>{/if}
      </section>
    {:else if host && agent && (agent.profile || agent.last || agent.test)}
      <section aria-label="CLI details">
        <strong>{host.host} · {agent.label}</strong> · {pickup[agent.pickup]}
        {#if host.checked_at}<div>Checked {stamp(host.checked_at)}{host.fresh ? '' : ' · Stale'}</div>{/if}
        {#if serviceMissing(agent)}<div>Check the service PATH for {agent.name}.</div>
        {:else if agent.profile === 'recognized'}<div>Login found · {agent.availability === 'Fit' ? 'Ready' : agent.availability}</div>
        {:else if agent.profile === 'go_login'}<div>Signed in to Go · Usage unavailable</div>
        {:else if agent.profile === 'unverified'}<div>Could not verify login</div>
        {:else if agent.profile === 'missing'}<div>CLI missing from PATH</div>{/if}
        {#if agent.last}{@render report(agent.last, 'Last report')}{/if}
        {#if agent.test}{@render report(agent.test, 'Test')}{/if}
      </section>
    {/if}
  {:else}
    <p>No CLI observations yet.</p>
  {/if}
</div>

<style>
  .machines { padding: var(--g2); font: var(--fs-ui)/1.5 var(--mono); overflow-wrap: anywhere; }
  header { display: flex; justify-content: space-between; gap: var(--g2); align-items: baseline; }
  th[scope="row"] { color: var(--fg-muted); font-size: var(--fs-meta); font-weight: normal; }
  p { margin: var(--g2) 0 0; }
  span, time, p { color: var(--fg-muted); font-size: var(--fs-ui); }
  .grid { overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; text-align: center; font-size: var(--fs-ui); }
  th, td { padding: 0 var(--g0); border-bottom: 1px solid var(--line); }
  th { width: var(--width-type-label); }
  th:first-child { text-align: left; white-space: nowrap; }
  button span, time { display: block; font-size: var(--fs-meta); font-weight: normal; }
  button { min-height: var(--tap); min-width: var(--tap); width: 100%; padding: var(--g1) 0; background: transparent; color: var(--fg); font: inherit; white-space: normal; line-height: 1.4; }
  button[aria-pressed="true"] { background: var(--surface-hi); }
  @media (hover: hover) and (pointer: fine) { button:hover { background: var(--surface-hi); } }
  b { font-weight: normal; color: var(--fg-muted); }
  .ready { font-weight: bold; color: var(--fg); }
  section { background: var(--row); padding: var(--g3); line-height: 1.5; margin-top: var(--g2); }
  .link { display: block; text-align: left; text-decoration: underline; }
</style>
