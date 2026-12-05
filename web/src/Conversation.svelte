<script lang="ts">
  import { onMount } from 'svelte';
  import type { Workspace, Thread, Submit } from './workspace.ts';
  let { data, thread, send, disabled }: { data: Workspace; thread: Thread; send: Submit; disabled: boolean } = $props();
  let comment = $state('');
  let loaded = $state(false);
  const comments = $derived(data.comments.filter(c => c.thread === thread.id));
  const head = $derived(data.wiki.publications.find(p => p.thread === thread.id && p.head));
  const covered = $derived(head?.basis?.coverage.count ?? 0);
  onMount(() => { comment = localStorage.getItem(`ac.workspace.comment.${thread.id}`) ?? ''; loaded = true; });
  $effect(() => { if (loaded) localStorage.setItem(`ac.workspace.comment.${thread.id}`, comment); });
  async function postComment() { if (await send({ operation: 'comment', thread: thread.id, body: comment })) comment = ''; }
</script>
<section class="conversation" aria-label="Conversation">
  <h3>Conversation <span class="muted">{comments.length}</span></h3>
  {#if head && comments.length > covered}<p class="muted">{comments.length - covered} messages are not covered by the published conclusion.</p>{/if}
  {#each comments as message, index (message.id)}
    <div class="message" class:uncovered={!!head && index >= covered}>
      <div class="meta"><strong>{message.actor === 'commander' ? 'Commander' : data.sessions.find(s => s.id === message.actor)?.label ?? message.actor}</strong><time datetime={message.recorded_at}>{new Date(message.recorded_at).toLocaleString()}</time></div>
      <p class="prose">{message.body}</p>
      {#if head && index >= covered}<span class="muted">Not covered by the current conclusion</span>{/if}
      <details><summary>Message provenance & receipt</summary><p><code>{message.id}</code> · <code>{message.source.snapshot}</code></p><p class="muted">{message.acknowledged_by.length ? `Acknowledged by ${message.acknowledged_by.join(', ')}` : 'No acknowledgement recorded'}. Receipt does not establish incorporation.</p></details>
    </div>
  {/each}
  <form onsubmit={event => { event.preventDefault(); void postComment(); }}><label>Add a comment<textarea bind:value={comment} rows="3" required maxlength="65536" placeholder="Clarify, ask a question, or share an observation."></textarea></label><div><button disabled={disabled}>Post comment</button></div></form>
</section>
<style>
  .conversation { margin-top: 32px; }
  .message { padding: 18px 0; border-top: 1px solid #e2e5dc; }
  .uncovered { border-left: 3px solid #c79a49; padding-left: 12px; }
  .meta { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 8px; font-size: .76rem; }
  time { color: #7b877b; font-size: .7rem; }
  .message p { margin: 9px 0; }
  form { padding-top: 20px; }
  details { margin-top: 12px; font-size: .75rem; }
  summary { cursor: pointer; }
  code { overflow-wrap: anywhere; }
</style>
