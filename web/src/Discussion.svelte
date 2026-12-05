<script lang="ts">
  import Conversation from './Conversation.svelte';
  import WikiPanel from './WikiPanel.svelte';
  import Delivery from './Delivery.svelte';
  import { can, safeLink, threadTitle, type Workspace, type Thread, type Submit } from './workspace.ts';
  let { data, thread, send, download, disabled }: { data: Workspace; thread: Thread; send: Submit; download: (id: string, title: string) => Promise<void>; disabled: boolean } = $props();
  let version = $state('');
  let anchor = $state('');
  let reason = $state('');
  let contextRevision = $state<number | null>(null);
  let session = $state('');
  let assignmentReason = $state('');
</script>
<article class="panel" aria-label="Selected conversation">
  <p class="muted">{thread.target.kind} conversation · context revision {thread.revision}</p>
  <h2>{threadTitle(data, thread)}</h2>
  <p class="muted">Assigned to {data.sessions.find(s => s.id === thread.session)?.label ?? 'Unassigned'}</p>
  {#if thread.target.kind === 'document'}
    <p>{#if safeLink(thread.target.reference)}<a href={safeLink(thread.target.reference)} target="_blank" rel="noreferrer">{thread.target.reference}</a>{:else}<code>{thread.target.reference}</code>{/if}</p>
    <p>Observed version: <code>{thread.target.version}</code></p>{#if thread.target.anchor}<blockquote class="prose">{thread.target.anchor}</blockquote>{/if}
  {/if}
  {#if thread.target.kind === 'main' && !thread.session}<p class="muted">The main role has no assigned receiver. Messages remain preserved here.</p>{/if}
  <WikiPanel {data} {thread} title={threadTitle(data, thread)} {send} {download} {disabled} />
  <Conversation {data} {thread} {send} {disabled} />
  <Delivery {data} {thread} />
  {#if can(data, 'manage', thread)}
    <details><summary>Update conversation context or route</summary>
      {#if thread.target.kind === 'document'}
        {#if contextRevision !== null}
          <form onsubmit={event => { event.preventDefault(); void send({ operation: 'context', thread: thread.id, revision: contextRevision, target: { ...thread.target, version, anchor: anchor || null }, reason }).then(ok => { if (ok) contextRevision = null; }); }}>
            <label>Observed version<input bind:value={version} required /></label><label>Quoted anchor<textarea bind:value={anchor} rows="3"></textarea></label><label>Reason for context change<input bind:value={reason} required /></label>
            <button disabled={disabled || contextRevision !== thread.revision}>Save context</button><button type="button" onclick={() => contextRevision = null}>Cancel context edit</button>
          </form>
        {:else}<button onclick={() => { if (thread.target.kind === 'document') { version = thread.target.version; anchor = thread.target.anchor ?? ''; contextRevision = thread.revision; } }}>Update observed document context</button>{/if}
      {/if}
      <form onsubmit={event => { event.preventDefault(); void send({ operation: 'assign', thread: thread.id, generation: thread.generation, expected: null, session: session || null, reason: assignmentReason }); }}>
        <label>Route to<select bind:value={session}><option value="">Unassigned</option>{#each data.sessions as member}<option value={member.id}>{member.label}</option>{/each}</select></label><label>Reason for route change<input bind:value={assignmentReason} required /></label><button disabled={disabled}>Update route</button>
      </form>
    </details>
  {/if}
</article>
<style>
  .panel { overflow-wrap: anywhere; }
  details { margin-top: 24px; border-top: 1px solid #dce2d8; padding-top: 16px; }
  summary { cursor: pointer; }
  form { margin-top: 20px; }
</style>
