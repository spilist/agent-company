<script lang="ts">
  import QuestionCard from './QuestionCard.svelte';
  import MessageImage from './MessageImage.svelte';
  import { tick } from 'svelte';
  import { amending } from './compose.generated.ts';
  import { actorName, pressed, type Workspace, type Thread, type Submit, type Target } from './workspace.ts';
  let { data, thread, send, disabled, loadImage, visit }: { data: Workspace; thread: Thread; send: Submit; disabled: boolean; loadImage: (id: string) => Promise<string>; visit: (target: Target) => void } = $props();
  const comments = $derived(data.comments.filter(c => c.thread === thread.id));
  let editing = $state('');
  let revision = $state('');
  const clock = (at: string) => new Date(at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  let list: HTMLElement;
  const answers = (id: string) => data.questions.some(q => q.answer === id);
  // An amendment is sent at once: the message is already with the workspace, and only its author may change it. An unchanged text closes the editor and a blank one keeps it open; neither is sent.
  async function amend(body: string) {
    const outcome = amending(answers(editing), !revision.trim(), revision === body);
    if (outcome === 'unchanged' || (outcome === 'accepted' && await send({ operation: 'amend', thread: thread.id, comment: editing, body: revision }))) editing = '';
  }
  // Every save key saves this edit, and Escape leaves the edit and not the conversation.
  function keyed(e: KeyboardEvent, body: string) {
    if (e.key === 'Escape') { e.preventDefault(); editing = ''; }
    else if (pressed(e) !== 'nothing') { e.preventDefault(); void amend(body); }
  }
  // The conversation opens at its latest message and follows a message that arrives, so a send is seen to land.
  $effect(() => { if (comments.length) void tick().then(() => list?.lastElementChild?.scrollIntoView({ block: 'end' })); });
</script>
<section aria-label="Conversation" class="conversation" bind:this={list!}>
  {#if !comments.length}<p class="muted">This space is ready for a conversation. The linked work and its original source are under Work & evidence.</p>{/if}
  {#each comments as message (message.id)}
    {@const question = data.questions.find(q => q.id === message.id)}
    <article class="message" class:human={message.actor === 'commander'} class:uncovered={message.mark === 'uncovered'} aria-label={`Message from ${actorName(data, message.actor)}`}>
      <div class="meta"><strong>{actorName(data, message.actor)}</strong><time datetime={message.recorded_at}>{clock(message.recorded_at)}</time>{#if message.amended}<span class="edited">Edited</span>{/if}{#if message.actor === data.actor && editing !== message.id && !answers(message.id)}<button class="edit" onclick={() => { editing = message.id; revision = message.body; }}>Edit</button>{/if}</div>
      {#if editing === message.id}
        <form class="amend" aria-label="Edit sent message" onsubmit={e => { e.preventDefault(); void amend(message.body); }}>
          <textarea aria-label="Edit message" bind:value={revision} rows="3" maxlength="65536" onkeydown={e => keyed(e, message.body)}></textarea>
          <div class="acts"><button type="submit" disabled={!revision.trim() || (disabled && revision !== message.body)}>Save edit</button><button type="button" onclick={() => editing = ''}>Cancel</button></div>
        </form>
      {:else}<p class="prose">{message.body}</p>{/if}
      {#if message.amended}<details class="original"><summary>Original · edited <time datetime={message.amended.at}>{clock(message.amended.at)}</time></summary><p class="prose">{message.amended.original}</p></details>{/if}
      {#each message.images ?? [] as image (image.id)}<MessageImage {image} load={loadImage} />{/each}
      {#if question}<QuestionCard {data} {question} {send} {disabled} {visit} />{/if}
      {#if message.mark === 'uncovered'}<p class="unread">Not covered by the adopted knowledge</p>{:else if message.mark === 'recent'}<p class="unread">New since the last interpretation</p>{/if}
      <details><summary>Source & receipt</summary><code>{message.id}</code><p class="muted">{message.actor === 'commander' ? 'Original human message' : 'Agent-authored message'} · {message.acknowledged_by.length ? `Read receipt from ${message.acknowledged_by.map(a => actorName(data, a)).join(', ')}` : 'No read receipt yet'}</p><code>{message.source.snapshot}</code></details>
    </article>
  {/each}
</section>
<style>
  .message { margin: 0; padding: 6px 0; border-bottom: 1px solid #f4f4f4; }.human { border-left: 3px solid #333; padding-left: 8px; }.uncovered { border-left: 3px solid #b45309; padding-left: 8px; }.meta { display: flex; justify-content: flex-start; align-items: baseline; flex-wrap: wrap; gap: 10px; font-size: 12px; color: #555; }.human .meta { color: #1c1c1c; }time { order: -1; font-size: 12px; color: #555; font-variant-numeric: tabular-nums; }.prose { font-size: 14px; line-height: 1.5; margin: 0; }.unread { color: #7a4a00; font-size: 12px; margin: 6px 0 0; }details { margin-top: 0; font-size: 11px; color: #888; }summary { cursor: pointer; }code { display: block; font-size: 12px; overflow-wrap: anywhere; margin-top: 6px; }
  .edited { color: #7a4a00; font-weight: 600; }.edit { margin-left: auto; border: 0; background: none; color: #1a4fa0; font-size: 12px; padding: 0 4px; }.amend textarea { min-height: 72px; font-size: 15px; margin: 4px 0; }.acts { display: flex; gap: 6px; }.acts button { font-size: 12px; padding: 1px 8px; }.original { font-size: 12px; color: #666; }.original .prose { font-size: 13px; color: #555; border-left: 2px solid #ddd; padding-left: 8px; margin: 2px 0 4px; }
  @media (max-width: 650px) { .amend textarea { font-size: 16px; } }
  @media (max-width: 650px), (pointer: coarse) { .edit, .acts button { min-height: 44px; min-width: 44px; }.acts { gap: 10px; }.original summary { min-height: 44px; display: flex; align-items: center; gap: 4px; } }
</style>
