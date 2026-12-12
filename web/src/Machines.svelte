<script lang="ts">
  import type { Machine, MachineWork, Workspace } from './workspace.ts';
  let { data, open }: { data: Workspace; open: (id: string) => void } = $props();
  const pickup = { off: 'Off', unobserved: 'Unobserved', test_only: 'Test only', in_use: 'In use' };
  const profile = { go_login: 'OpenCode Go login found. Daemon cannot read its usage. Use manual pickup.', recognized: 'Recognized', missing: 'CLI missing from PATH', unverified: 'Cannot verify CLI profile' };
  const stamp = (at: number | string) => new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  const machines: Machine[] = $derived(data.seat?.machines ?? []);
</script>

{#snippet report(work: MachineWork, label: string)}
  {@const task = data.journal.tasks.find(t => t.id === work.task)}
  {@const thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === work.task)}
  <div class="record">
    {label} · {work.seat_start == null ? 'Origin unknown' : work.seat_start ? 'Seat loop' : 'No seat-loop record'} · {stamp(work.reported_at)}
    {#if thread}
      <button title={work.report} onclick={() => open(thread.id)}>{task?.revisions.at(-1)?.title ?? work.task}</button>
    {:else}
      {work.task}
    {/if}
  </div>
{/snippet}

<details class="machines">
  <summary>Machines and CLIs</summary>
  {#each machines as machine (machine.host)}
    <section aria-label={machine.host}>
      <header>
        <strong>{machine.host}</strong>
        {#if !machine.local} · Remote pickup unavailable{/if}
        <div>{machine.checked_at ? 'Checked ' + stamp(machine.checked_at) + (machine.fresh ? '' : ' · Stale or clock mismatch') : 'No check recorded'}</div>
      </header>
      {#each machine.agents as agent (agent.name)}
        <div class="agent" role="group" aria-label={agent.name}>
          <div class="name"><strong>{agent.name}</strong><span>Pickup · {pickup[agent.pickup]}</span></div>
          <div>{machine.fresh && agent.profile ? profile[agent.profile] : 'Recognition unknown'}{#if machine.fresh && agent.availability !== 'Unavailable' && agent.profile} · {agent.availability}{/if}</div>
          {#if agent.last}
            {@render report(agent.last, 'Last report')}
          {:else}
            <div class="record">No verified report</div>
          {/if}
          {#if agent.test}{@render report(agent.test, 'Test')}{/if}
        </div>
      {/each}
    </section>
  {:else}
    No machine observations yet.
  {/each}
</details>

<style>
  .machines { font-size: var(--fs-body); overflow-wrap: anywhere; line-height: 1.45; }
  summary { cursor: pointer; min-height: var(--tap); align-content: center; font-weight: 600; }
  header { background: var(--surface-hi); padding: var(--g3); }
  .agent { padding: var(--g3); border-bottom: 1px solid var(--line); }
  .name { display: flex; gap: var(--g2); flex-wrap: wrap; justify-content: space-between; }
  .record, header div { color: var(--fg-muted); font-size: var(--fs-ui); }
  button { display: block; text-align: left; background: transparent; padding: 0; text-decoration: underline; min-height: var(--tap); color: var(--fg); overflow-wrap: anywhere; white-space: normal; }
</style>
