<script lang="ts">
  import { onMount } from 'svelte';
  import { written } from './input-status.ts';
  import type { ImageRef, Outbox, Target } from './workspace.ts';
  let { context, target, thread, outbox, upload, label, placeholder, wrote = () => {} }: { context: string; target: Target; thread: string | null; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; label: string; placeholder: string; wrote?: () => void } = $props();
  let body = $state('');
  let images = $state<ImageRef[]>([]);
  let loaded = $state(false);
  let uploading = $state(false);
  let problem = $state('');
  let editing = $state('');
  let revision = $state('');
  let input: HTMLInputElement;
  const key = $derived(`ac.compose.${context}`);
  const mine = $derived(outbox.items.filter(item => item.context === context));
  const ready = $derived(loaded && !uploading && (!!body.trim() || images.length > 0));
  const total = $derived(outbox.items.length + (ready ? 1 : 0));
  onMount(() => {
    try { const draft = JSON.parse(localStorage.getItem(key) ?? '{}'); body = draft.body ?? (thread ? localStorage.getItem(`ac.workspace.comment.${thread}`) : '') ?? ''; images = draft.images ?? []; } catch { problem = 'The saved draft is unreadable. Its original storage has been retained.'; }
    loaded = true;
  });
  $effect(() => { if (!loaded) return; if (body || images.length) localStorage.setItem(key, JSON.stringify({ body, images })); else localStorage.removeItem(key); });
  async function attach(files: File[]) {
    uploading = true; problem = '';
    try { for (const file of files) { if (images.length >= 8) throw new Error('A message can include up to eight images.'); images = [...images, await upload(file)]; } }
    catch (e) { problem = e instanceof Error ? e.message : String(e); }
    finally { uploading = false; }
  }
  function write() {
    if (!ready) return;
    const ids = images.length ? images.map(i => i.id) : undefined;
    outbox.write(context, thread ? { operation: 'comment', thread, body, images: ids } : { operation: 'discuss', target, body, session: null, images: ids }, images);
    body = ''; images = []; wrote();
  }
  function revise() { const item = mine.find(i => i.key === editing); if (item && (revision.trim() || item.images.length)) outbox.revise(editing, revision); editing = ''; }
  // Ctrl/⌘+Enter keeps the text as written; with Shift it also sends everything written, as the page-wide key does.
  function keyed(e: KeyboardEvent, keep: () => void) {
    if (e.key !== 'Enter' || !(e.metaKey || e.ctrlKey) || e.isComposing || e.keyCode === 229) return;
    e.preventDefault(); keep();
    if (e.shiftKey) void outbox.sendAll();
  }
  function paste(e: ClipboardEvent) { const files = [...(e.clipboardData?.files ?? [])].filter(f => f.type.startsWith('image/')); if (files.length) { e.preventDefault(); void attach(files); } }
</script>
<form class="composer" aria-label={`${label} composer`} onsubmit={e => { e.preventDefault(); write(); void outbox.sendAll(); }}>
  {#each mine as item (item.key)}
    {@const locked = outbox.locked === item.key}
    <div class="written" role="group" aria-label="Written message">
      <p class="state">{locked ? 'Sending' : written}{#if item.images.length}{' · '}{item.images.length} {item.images.length === 1 ? 'image' : 'images'}{/if}</p>
      {#if editing === item.key}
        <textarea aria-label="Edit written message" bind:value={revision} rows="2" maxlength="65536" onkeydown={e => keyed(e, revise)}></textarea>
        <div class="acts"><button type="button" onclick={revise}>Save</button><button type="button" onclick={() => editing = ''}>Cancel</button></div>
      {:else}
        <p class="prose">{item.command.body}</p>
        <div class="acts"><button type="button" disabled={locked} onclick={() => { editing = item.key; revision = item.command.body; }}>Edit</button><button type="button" disabled={locked} onclick={() => outbox.remove(item.key)}>Delete</button></div>
      {/if}
    </div>
  {/each}
  <div class="row">
    <input bind:this={input!} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label="Attach images" onchange={() => { void attach([...input.files ?? []]); input.value = ''; }} />
    <button class="attach" type="button" aria-label="Attach an image" title={uploading ? 'Preserving image…' : 'Attach an image'} disabled={!outbox.online || uploading} onclick={() => input.click()}><span aria-hidden="true">{uploading ? '…' : '＋'}</span></button>
    <textarea aria-label={label} bind:value={body} rows="1" {placeholder} maxlength="65536" onpaste={paste} onkeydown={e => keyed(e, write)}></textarea>
    <button class="write" type="button" title="Keep as written · Ctrl / ⌘ + Enter" disabled={!ready} onclick={write}>Write</button>
    <button class="send" type="submit" aria-label={total > 1 ? `Send all ${total} messages` : 'Send message'} title="Send everything written · Ctrl / ⌘ + Shift + Enter" disabled={!outbox.online || outbox.sending || uploading || !loaded || !total}><span aria-hidden="true">↑</span>{#if total > 1}<span aria-hidden="true">{total}</span>{/if}</button>
  </div>
  {#if images.length}<div class="chips">{#each images as image (image.id)}<button type="button" class="image-chip" aria-label="Remove attached image" onclick={() => images = images.filter(i => i.id !== image.id)}>Image · ×</button>{/each}</div>{/if}
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
</form>
<style>
  .composer { background: #fff; padding: 8px; display: grid; gap: 6px; border-top: 1px solid #ddd; }
  .written { border: 1px dashed #b45309; border-radius: 8px; background: #fffaf0; padding: 6px 8px; }.state { margin: 0; font-size: 11px; font-weight: 600; color: #7a4a00; }.written .prose { margin: 2px 0; font-size: 14px; }
  .acts { display: flex; gap: 6px; }.acts button { font-size: 12px; padding: 1px 8px; }.written textarea { min-height: 60px; font-size: 15px; margin: 4px 0; }
  .row { display: grid; grid-template-columns: auto 1fr auto auto; gap: 6px; align-items: end; }
  .row textarea { min-width: 0; min-height: 42px; max-height: 168px; field-sizing: content; resize: none; font-size: 15px; line-height: 1.4; padding: 9px 10px; border-radius: 10px; }textarea::placeholder { color: #777; }
  .send, .attach, .write { height: 42px; min-width: 42px; border-radius: 10px; line-height: 1; }.send, .attach { padding: 0 6px; font-size: 18px; }.write { padding: 0 10px; font-size: 13px; }.send { background: #1a5fb4; color: #fff; border-color: #1a5fb4; display: flex; align-items: center; justify-content: center; gap: 3px; }.send span + span { font-size: 13px; }.send:hover { background: #1a4fa0; }.attach { background: #f6f6f6; }
  input { display: none; }.chips { display: flex; flex-wrap: wrap; gap: 4px; }.image-chip { font-size: 12px; padding: 2px 5px; }.problem { margin: 0; font-size: 13px; color: #b3261e; }
  @media (max-width: 650px) { .row textarea, .written textarea { font-size: 16px; } }
</style>
