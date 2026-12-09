<script lang="ts">
  import QuestionCard from './QuestionCard.svelte';
  import MessageImage from './MessageImage.svelte';
  import { actorName, type Workspace, type Thread, type Submit, type Target } from './workspace.ts';
  let { data, thread, send, disabled, loadImage, visit }: { data: Workspace; thread: Thread; send: Submit; disabled: boolean; loadImage: (id: string) => Promise<string>; visit: (target: Target) => void } = $props();
  const comments = $derived(data.comments.filter(c => c.thread === thread.id));
</script>
<section aria-label="Conversation" class="conversation">
  {#if !comments.length}<p class="muted">This space is ready for a conversation. The linked work and its original source are under Work & evidence.</p>{/if}
  {#each comments as message (message.id)}
    {@const question = data.questions.find(q => q.id === message.id)}
    <article class="message" class:human={message.actor === 'commander'} class:uncovered={message.mark === 'uncovered'} aria-label={`Message from ${actorName(data, message.actor)}`}>
      <div class="meta"><strong>{actorName(data, message.actor)}</strong><time datetime={message.recorded_at}>{new Date(message.recorded_at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })}</time></div>
      <p class="prose">{message.body}</p>
      {#each message.images ?? [] as image (image.id)}<MessageImage {image} load={loadImage} />{/each}
      {#if question}<QuestionCard {data} {question} {send} {disabled} {visit} />{/if}
      {#if message.mark === 'uncovered'}<p class="unread">Not covered by the adopted knowledge</p>{:else if message.mark === 'recent'}<p class="unread">New since the last interpretation</p>{/if}
      <details><summary>Source & receipt</summary><code>{message.id}</code><p class="muted">{message.actor === 'commander' ? 'Original human message' : 'Agent-authored message'} · {message.acknowledged_by.length ? `Read receipt from ${message.acknowledged_by.map(a => actorName(data, a)).join(', ')}` : 'No read receipt yet'}</p><code>{message.source.snapshot}</code></details>
    </article>
  {/each}
</section>
<style>
  .message { margin: 0; padding: 6px 0; border-bottom: 1px solid #f4f4f4; }.human { border-left: 3px solid #333; padding-left: 8px; }.uncovered { border-left: 3px solid #b45309; padding-left: 8px; }.meta { display: flex; justify-content: flex-start; align-items: baseline; flex-wrap: wrap; gap: 10px; font-size: 12px; color: #555; }.human .meta { color: #1c1c1c; }time { order: -1; font-size: 12px; color: #555; font-variant-numeric: tabular-nums; }.prose { font-size: 15px; line-height: 1.6; margin: 0; }.unread { color: #7a4a00; font-size: 12px; margin: 6px 0 0; }details { margin-top: 0; font-size: 11px; color: #888; }summary { cursor: pointer; }code { display: block; font-size: 12px; overflow-wrap: anywhere; margin-top: 6px; }
</style>
