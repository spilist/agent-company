<script lang="ts">
  import { onMount } from 'svelte';
  import type { ImageRef, Submit, Target } from './workspace.ts';
  let { context, title, target, thread, send, disabled, upload, newConversation }: { context: string; title: string; target: Target; thread: string | null; send: Submit; disabled: boolean; upload: (file: File) => Promise<ImageRef>; newConversation: () => void } = $props();
  let body = $state('');
  let images = $state<ImageRef[]>([]);
  let loaded = $state(false);
  let mounted = false;
  let uploading = $state(false);
  let problem = $state('');
  let input: HTMLInputElement;
  let textarea: HTMLTextAreaElement;
  const key = $derived(`ac.compose.${context}`);
  onMount(() => {
    mounted = true;
    try { const draft = JSON.parse(localStorage.getItem(key) ?? '{}'); body = draft.body ?? (thread ? localStorage.getItem(`ac.workspace.comment.${thread}`) : '') ?? ''; images = draft.images ?? []; } catch { problem = 'The saved draft is unreadable. Its original storage has been retained.'; }
    loaded = true;
    return () => { mounted = false; };
  });
  $effect(() => { if (loaded) localStorage.setItem(key, JSON.stringify({ body, images })); });
  async function attach(files: File[]) {
    uploading = true; problem = '';
    try { for (const file of files) { if (images.length >= 8) throw new Error('A message can include up to eight images.'); images = [...images, await upload(file)]; } }
    catch (e) { problem = e instanceof Error ? e.message : String(e); }
    finally { uploading = false; }
  }
  async function post() {
    const submittedBody = body;
    const submittedImages = JSON.stringify(images);
    const command = thread ? { operation: 'comment', thread, body, images: images.length ? images.map(i => i.id) : undefined } : { operation: 'discuss', target, body, session: null, images: images.length ? images.map(i => i.id) : undefined };
    if (await send(command) && mounted && body === submittedBody && JSON.stringify(images) === submittedImages) { body = ''; images = []; }
  }
  function paste(e: ClipboardEvent) { const files = [...(e.clipboardData?.files ?? [])].filter(f => f.type.startsWith('image/')); if (files.length) { e.preventDefault(); void attach(files); } }
</script>
<form class="composer" aria-label="Message composer" onsubmit={e => { e.preventDefault(); void post(); }}>
  <div class="context"><span>{thread ? 'Conversation' : 'New conversation'} · <strong>{title}</strong></span>{#if thread}<button type="button" onclick={newConversation}>New post-it ＋</button>{/if}</div>
  <div class="input-row"><textarea bind:this={textarea!} aria-label="Message" bind:value={body} rows="1" placeholder={thread ? 'Continue the conversation…' : 'What would you like to make possible?'} maxlength="65536" onpaste={paste} onkeydown={e => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); if (!disabled && !uploading && (body.trim() || images.length)) void post(); } }}></textarea><button class="send" type="submit" aria-label="Send message" disabled={disabled || uploading || !loaded || (!body.trim() && !images.length)}><span aria-hidden="true">↑</span></button></div>
  <div class="composer-foot"><input bind:this={input!} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label="Attach images" onchange={() => { void attach([...input.files ?? []]); input.value = ''; }} /><button class="attach" type="button" aria-label="Attach an image" title={uploading ? 'Preserving image…' : 'Attach an image'} disabled={disabled || uploading} onclick={() => input.click()}><span aria-hidden="true">{uploading ? '…' : '＋'}</span></button>{#each images as image (image.id)}<button type="button" class="image-chip" aria-label="Remove attached image" onclick={() => images = images.filter(i => i.id !== image.id)}>Image · ×</button>{/each}<span class="hint">Ctrl / ⌘ + Enter</span></div>
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
</form>
<style>
  .composer { width: min(880px, 100%); background: #fff; padding: 8px; display: grid; grid-template-columns: auto 1fr auto; gap: 4px 6px; align-items: end; }
  .context { grid-column: 1 / -1; display: flex; align-items: center; gap: 6px; color: #666; font-size: 12px; line-height: 1.3; }.context > span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.context strong { color: #1c1c1c; }.context button { margin-left: auto; border: 0; background: none; white-space: nowrap; padding: 0 4px; min-height: 0; color: #1a4fa0; font-size: 12px; }
  .input-row, .composer-foot { display: contents; }textarea { grid-column: 2; grid-row: 2; min-width: 0; min-height: 42px; max-height: 168px; field-sizing: content; resize: none; font-size: 15px; line-height: 1.4; padding: 9px 10px; border-radius: 10px; }textarea::placeholder { color: #777; }
  .send, .attach { height: 42px; min-width: 42px; padding: 0; border-radius: 10px; font-size: 18px; line-height: 1; }.send { grid-column: 3; grid-row: 2; background: #1a5fb4; color: #fff; border-color: #1a5fb4; }.send:hover { background: #1a4fa0; }.attach { grid-column: 1; grid-row: 2; background: #f6f6f6; }
  input { display: none; }.hint { display: none; }.image-chip { grid-column: 2; justify-self: start; font-size: 12px; padding: 2px 5px; }.problem { grid-column: 1 / -1; margin: 4px 0 0; font-size: 13px; color: #b3261e; }
  @media (max-width: 650px) { textarea { font-size: 16px; } }
</style>
