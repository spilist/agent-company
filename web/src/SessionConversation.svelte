<script lang="ts">
  import { messageOutcomes, type Workspace } from './workspace.ts';

  let { session, data, open, start, ready }: {
    session: string; data: Workspace; open: (id: string) => void;
    start?: (session: string) => void; ready: boolean;
  } = $props();

  const assigned = $derived(data.threads.filter(t => t.session === session));
  function receipt(thread: string) {
    const message = data.comments.findLast(c => c.thread === thread && c.actor === 'commander');
    if (!message) return 'No commander message';
    const read = message.acknowledged_by.includes(session);
    // A commander outcome links a message ID, without the version answered.
    const answered = messageOutcomes(data, message.id).some(o =>
      o.thread === thread && o.kind === 'answered' && data.comments.some(c =>
        c.id === o.reference && c.actor === session && c.thread === thread && c.sequence > message.sequence));
    const reply = message.amended ? 'Reply unverified after edit' : answered ? 'Linked reply' : 'No linked reply';
    return `Latest commander message · ${read ? 'Acknowledged' : 'No acknowledgement'} · ${reply}`;
  }
</script>

<p>{session} · {assigned.length ? 'Assigned conversations' : 'No assigned conversations'}</p>
{#each assigned as thread (thread.id)}
  <button onclick={() => open(thread.id)}>{thread.id}</button>
  <p>{receipt(thread.id)}</p>
{/each}
{#if ready && start}
  <p>Start a separate conversation asking this session to acknowledge and reply. Delivery waits for safe input. Its credential and return path are unverified.</p>
  <button onclick={() => start?.(session)}>Ask {session} to reply</button>
{/if}

<style>
  button { min-height: var(--tap); max-width: 100%; white-space: normal; overflow-wrap: anywhere; }
  p { font: var(--fs-body)/1.4 var(--sans); margin: var(--g1) 0; }
</style>
