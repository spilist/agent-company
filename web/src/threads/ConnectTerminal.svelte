<script lang="ts">
  import Notice from '../shared/Notice.svelte';
  import { actorName, type Thread, type ThreadsState } from './threads.ts';
  type Pane = { pane: string; agent: string; folder: string; said: string; provider_session: string | null; obstacle: string | null };
  let { data, thread, refresh, root, token, disabled }: { data: ThreadsState; thread: Thread; refresh: () => Promise<void>; root: string; token: string; disabled: boolean } = $props();
  const offered = $derived(data.actor === 'commander' && !!data.overlord && thread.target.kind !== 'task' && !thread.id.startsWith('terminal-') && thread.route_role === 'main');
  let open = $state(false), panes = $state<Pane[]>(), problem = $state(''), busy = $state(false);
  async function ask(path: string, body?: object) {
    busy = true; problem = '';
    try {
      const response = await fetch(`${root.replace(/\/$/, '')}/api/${path}`, {
        method: body ? 'POST' : 'GET', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
        body: body && JSON.stringify(body), signal: AbortSignal.timeout(15000)
      });
      const answer = await response.json();
      if (!response.ok) throw new Error(answer.error);
      return answer;
    } catch (error) { problem = error instanceof Error && error.message ? error.message : 'The workspace did not answer.'; }
    finally { busy = false; }
  }
  async function list() { panes = undefined; panes = (await ask(`connect?thread=${encodeURIComponent(thread.id)}`))?.panes; }
  async function connect({ pane, provider_session }: Pane) {
    if (await ask('connect', { key: crypto.randomUUID(), thread: thread.id, pane, provider_session })) { open = false; await refresh(); }
  }
  async function disconnect() {
    const command = { operation: 'return_thread', thread: thread.id, generation: thread.generation, session: thread.session };
    if (await ask('commands', { key: crypto.randomUUID(), command })) await refresh();
  }
</script>

{#if thread.connected && data.actor === 'commander'}
  <div class="terminal"><p>Connected to your terminal: <b>{actorName(data, thread.session ?? '')}</b>. What you type there and its answers are copied here.</p>
    <button type="button" disabled={disabled || busy} onclick={disconnect}>{busy ? 'Disconnecting…' : 'Disconnect'}</button>
    {#if problem}<Notice id="terminal-connect-problem">{problem}</Notice>{/if}</div>
{:else if offered}
  <details class="terminal" bind:open ontoggle={event => { if (event.currentTarget.open) void list(); }}><summary>Connect a terminal you opened</summary>
    <p>While connected, <b>everything</b> you type in that terminal and its answers are copied into this conversation, also what is unrelated. Nothing said before is copied. Messages you write here are typed there.</p>
    {#if problem}<Notice id="terminal-connect-problem">{problem}</Notice>{/if}
    {#if busy && !panes}<p>Reading terminals…</p>{/if}
    {#if panes}<ul aria-label="Terminals on this machine">{#each panes as pane (pane.pane)}
      <li><div><b>{pane.agent}</b> in {pane.folder} <span class="dim">{pane.pane}</span>
        {#if pane.said}<span class="said">{pane.said}</span>{/if}
        {#if pane.obstacle}<Notice id="terminal-connect-obstacle" class="obstacle">Cannot connect: {pane.obstacle}</Notice>{/if}</div>
        {#if !pane.obstacle}<button type="button" disabled={disabled || busy} aria-label={`Connect ${pane.agent} in ${pane.folder} ${pane.pane}`} onclick={() => connect(pane)}>Connect</button>{/if}</li>
    {:else}<li>No agent session is open on this machine.</li>{/each}</ul>
    <p class="dim">Only terminals on the workspace's own machine are listed.</p>{/if}
  </details>
{/if}

<style>
  .terminal { margin: 0 0 var(--g4); font-size: var(--fs-ui); line-height: 1.5; overflow-wrap: anywhere; }
  p { margin: var(--g2) 0; }
  summary { cursor: pointer; min-height: var(--tap); align-content: center; font-weight: 700; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; justify-content: space-between; align-items: center; gap: var(--g3); padding: var(--g2) 0; border-top: 1px solid var(--line); }
  li div { min-width: 0; }
  .said { overflow: hidden; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .dim { color: var(--dim); }
  li :global(.obstacle) { margin: 0; color: var(--dim); }
  button { flex: none; min-height: var(--tap); padding: 0 var(--g4); }
</style>
