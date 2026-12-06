<script lang="ts">
  import QuestionCard from './QuestionCard.svelte';
  import MessageImage from './MessageImage.svelte';
  import { actorName, latestFrame, type Workspace, type Thread, type Submit, type Target } from './workspace.ts';
  let { data, thread, send, disabled, loadImage, visit }: { data: Workspace; thread: Thread; send: Submit; disabled: boolean; loadImage: (id: string) => Promise<string>; visit: (target: Target) => void } = $props();
  const comments = $derived(data.comments.filter(c => c.thread === thread.id));
  const frame = $derived(latestFrame(data, thread));
  const head = $derived(data.wiki.publications.find(p => p.thread === thread.id && p.head));
</script>
<section aria-label="Conversation" class="conversation">
  {#if !comments.length}<p class="muted">This space is ready for a conversation. The linked work and its original source are under Work & evidence.</p>{/if}
  {#each comments as message, index (message.id)}
    {@const question = data.questions.find(q => q.id === message.id)}
    {@const uncovered = !!head && index >= (head.basis?.coverage.count ?? 0)}
    <article class="message" class:human={message.actor === 'commander'} class:uncovered aria-label={`Message from ${actorName(data, message.actor)}`}>
      <div class="meta"><strong>{actorName(data, message.actor)}</strong><time datetime={message.recorded_at}>{new Date(message.recorded_at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })}</time></div>
      <p class="prose">{message.body}</p>
      {#each message.images ?? [] as image (image.id)}<MessageImage {image} load={loadImage} />{/each}
      {#if question}<QuestionCard {data} {question} {send} {disabled} {visit} />{/if}
      {#if uncovered}<p class="unread">Not covered by the adopted knowledge</p>{:else if frame && index >= frame.basis.coverage.count}<p class="unread">New since the last interpretation</p>{/if}
      <details><summary>Source & receipt</summary><code>{message.id}</code><p class="muted">{message.actor === 'commander' ? 'Original human message' : 'Agent-authored message'} · {message.acknowledged_by.length ? `Read receipt from ${message.acknowledged_by.map(a => actorName(data, a)).join(', ')}` : 'No read receipt yet'}</p><code>{message.source.snapshot}</code></details>
    </article>
  {/each}
</section>
<style>
  .message { margin: 0 0 24px; padding: 17px 18px; background: #f4f4ed; border-radius: 3px 12px 12px 12px; border: 1px solid #e1e3d8; }.human { background: #fffaf0; border-color: #e8ddc5; border-radius: 12px 3px 12px 12px; }.uncovered { border-left: 3px solid #c5a265; }.meta { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 8px; font-size: 11px; }time { font-size: 10px; color: #909486; }.prose { font-size: 13px; line-height: 1.75; margin: 10px 0 0; }.unread { color: #94713f; font-size: 10px; margin: 12px 0 0; }details { margin-top: 14px; font-size: 10px; color: #8b8f80; }summary { cursor: pointer; }code { display: block; font-size: 10px; overflow-wrap: anywhere; margin-top: 9px; }
</style>
