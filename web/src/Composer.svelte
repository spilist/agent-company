<script lang="ts">
  import { onMount } from 'svelte';
  import { written } from './input-status.ts';
  import { contextOf, pressed, type Draft, type ImageRef, type Outbox, type Target } from './workspace.ts';
  let { context, target, thread, outbox, upload, loadImage, label, placeholder, wrote = () => {} }: { context: string; target: Target; thread: string | null; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string>; label: string; placeholder: string; wrote?: () => void } = $props();
  let body = $state('');
  let images = $state<ImageRef[]>([]);
  let loaded = $state(false);
  let uploading = $state(false);
  let problem = $state('');
  let editing = $state('');
  let revision = $state('');
  let removed = $state<Draft | null>(null);
  let input: HTMLInputElement;
  const key = $derived(`ac.compose.${context}`);
  const mine = $derived(outbox.items.filter(item => contextOf(item.command) === context));
  const ready = $derived(loaded && !uploading && (!!body.trim() || images.length > 0));
  const total = $derived(outbox.items.length + (ready ? 1 : 0));
  const elsewhere = $derived(outbox.items.length - mine.length);
  onMount(() => {
    try { const draft = JSON.parse(localStorage.getItem(key) ?? '{}'); body = draft.body ?? ''; images = draft.images ?? []; } catch { problem = 'The saved draft is unreadable. Its original storage has been retained.'; }
    loaded = true;
  });
  $effect(() => { if (!loaded) return; if (body || images.length) localStorage.setItem(key, JSON.stringify({ body, images })); else localStorage.removeItem(key); });
  // An open edit is saved before anything is sent, so sending never drops it.
  $effect(() => { if (editing) return outbox.hold(revise); });
  async function attach(files: File[]) {
    uploading = true; problem = '';
    try { for (const file of files) { if (images.length >= 8) throw new Error('A message can include up to eight images.'); images = [...images, await upload(file)]; } }
    catch (e) { problem = e instanceof Error ? e.message : String(e); }
    finally { uploading = false; }
  }
  // Answers false only when typed text could not be kept; it then stays in the input. A second press waits for the first, so quick typing loses nothing.
  let turn: Promise<unknown> = Promise.resolve();
  function write() { const next = turn.then(keep); turn = next; return next; }
  async function keep() {
    if (!ready) return !uploading;
    const text = body; const ids = images.length ? images.map(i => i.id) : undefined;
    const kept = await outbox.write(thread ? { operation: 'comment', thread, body: text, images: ids } : { operation: 'discuss', target, body: text, session: null, images: ids });
    if (kept) { if (body === text) body = ''; images = []; removed = null; wrote(); }
    return kept;
  }
  // An emptied edit keeps the editor open: the written text is deleted only by Delete.
  async function revise() {
    const item = mine.find(i => i.id === editing);
    if (!item) { editing = ''; return true; }
    if (!revision.trim() && !item.command.images?.length) return false;
    if (!await outbox.revise(item.id, revision)) return false;
    editing = ''; return true;
  }
  async function remove(item: Draft) { if (await outbox.remove(item.id)) removed = item; }
  async function restore() { if (removed && await outbox.write($state.snapshot(removed.command))) removed = null; }
  // Ctrl/⌘+Enter keeps the text as written; with Shift it also sends everything written. Escape leaves an edit, not the conversation.
  function keyed(e: KeyboardEvent, save: () => Promise<boolean>) {
    if (e.key === 'Escape' && editing && save === revise) { e.preventDefault(); editing = ''; return; }
    const action = pressed(e);
    if (action === 'nothing') return;
    e.preventDefault();
    void save().then(kept => { if (kept && action === 'send') void outbox.sendAll(); });
  }
  function paste(e: ClipboardEvent) { const files = [...(e.clipboardData?.files ?? [])].filter(f => f.type.startsWith('image/')); if (files.length) { e.preventDefault(); void attach(files); } }
</script>
{#snippet thumb(id: string)}{#await loadImage(id)}<span class="muted">…</span>{:then url}<img src={url} alt="Attached" />{:catch}<span class="muted">Image unavailable</span>{/await}{/snippet}
<form class="composer" aria-label={`${label} composer`} onsubmit={e => { e.preventDefault(); void write().then(kept => { if (kept) void outbox.sendAll(); }); }}>
  {#if mine.length || removed}<div class="kept-list">
    {#each mine as item (item.id)}
      {@const locked = outbox.locked === item.id}
      <div class="written" role="group" aria-label="Written message">
        <p class="state">{locked ? 'Sending' : written}</p>
        {#if editing === item.id}
          <textarea aria-label="Edit written message" bind:value={revision} rows="2" maxlength="65536" onkeydown={e => keyed(e, revise)}></textarea>
          <div class="acts"><button type="button" disabled={!revision.trim() && !item.command.images?.length} onclick={() => void revise()}>Save</button><button type="button" onclick={() => editing = ''}>Cancel</button></div>
        {:else}
          <p class="prose">{item.command.body}</p>
          <div class="acts"><button type="button" disabled={locked} onclick={() => { editing = item.id; revision = item.command.body; }}>Edit</button><button type="button" disabled={locked} onclick={() => void remove(item)}>Delete</button></div>
        {/if}
        {#if item.command.images?.length}<div class="thumbs">{#each item.command.images as id (id)}{@render thumb(id)}{/each}</div>{/if}
      </div>
    {/each}
    {#if removed}<p class="undo" role="status">Written message deleted. <button type="button" onclick={() => void restore()}>Undo delete</button></p>{/if}
  </div>{/if}
  <textarea class="text" aria-label={label} bind:value={body} rows="1" {placeholder} maxlength="65536" onpaste={paste} onkeydown={e => keyed(e, write)}></textarea>
  {#if images.length}<div class="thumbs">{#each images as image (image.id)}<span class="thumb">{@render thumb(image.id)}<button type="button" class="unattach" aria-label="Remove attached image" onclick={() => images = images.filter(i => i.id !== image.id)}>×</button></span>{/each}</div>{/if}
  <div class="row">
    <input bind:this={input!} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label="Attach images" onchange={() => { void attach([...input.files ?? []]); input.value = ''; }} />
    <button class="attach" type="button" aria-label="Attach an image" title={uploading ? 'Preserving image…' : 'Attach an image'} disabled={!outbox.online || uploading} onclick={() => input.click()}><span aria-hidden="true">{uploading ? '…' : '＋'}</span></button>
    <button class="write" type="button" title="Keep as written, to send later · Ctrl / ⌘ + Enter" disabled={!ready} onclick={() => void write()}>Write</button>
    <button class="send" type="submit" title="Sends everything written on every post-it · Ctrl / ⌘ + Shift + Enter" disabled={!outbox.online || outbox.sending || uploading || !loaded || !total}><span>{ready ? total > 1 ? `Write and send all (${total})` : 'Send' : total ? `Send all (${total})` : 'Send'}</span>{#if elsewhere}<small>{elsewhere} on other post-its</small>{/if}</button>
  </div>
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
</form>
<style>
  .composer { background: #fff; padding: 8px; display: grid; gap: 6px; border-top: 1px solid #ddd; }
  /* What is written scrolls above the input, so a long written message never pushes the input out of view. */
  .kept-list { display: grid; gap: 6px; max-height: min(190px, calc(var(--visible-height, 100dvh) * .22)); overflow-y: auto; overscroll-behavior: contain; }
  .written { border: 1px dashed #b45309; border-radius: 8px; background: #fffaf0; padding: 6px 8px; }.state { margin: 0; font-size: 11px; font-weight: 600; color: #7a4a00; }.written .prose { margin: 2px 0; font-size: 14px; }
  .acts { display: flex; gap: 6px; }.acts button, .undo button { font-size: 12px; padding: 1px 8px; }.written textarea { min-height: 60px; font-size: 15px; margin: 4px 0; }.undo { margin: 0; font-size: 12px; color: #555; }
  .row { display: flex; gap: 6px; align-items: stretch; justify-content: flex-end; }.attach { margin-right: auto; }
  .text { min-width: 0; min-height: 42px; max-height: min(168px, calc(var(--visible-height, 100dvh) * .22)); field-sizing: content; resize: none; font-size: 15px; line-height: 1.4; padding: 9px 10px; border-radius: 10px; }textarea::placeholder { color: #777; }
  .send, .attach, .write { min-height: 42px; min-width: 44px; border-radius: 10px; line-height: 1.15; }.attach { padding: 0 6px; font-size: 18px; background: #f6f6f6; }.write, .send { padding: 2px 12px; font-size: 13px; }.send { background: #1a5fb4; color: #fff; border-color: #1a5fb4; display: grid; justify-items: center; align-content: center; font-weight: 600; }.send small { font-size: 11px; font-weight: 400; }.send:hover { background: #1a4fa0; }
  input { display: none; }.thumbs { display: flex; flex-wrap: wrap; gap: 6px; align-items: end; max-height: 78px; overflow-y: auto; }.thumbs img { display: block; width: 56px; height: 56px; object-fit: cover; border: 1px solid #ccc; border-radius: 4px; }.thumb { display: flex; align-items: end; gap: 2px; }.unattach { padding: 0 8px; font-size: 16px; }.problem { margin: 0; font-size: 13px; color: #b3261e; }
  @media (max-width: 650px) { .text, .written textarea { font-size: 16px; } }
  @media (max-width: 650px), (pointer: coarse) { .acts button, .undo button, .unattach, .send, .attach, .write { min-height: 44px; min-width: 44px; }.acts { gap: 10px; } }
</style>
