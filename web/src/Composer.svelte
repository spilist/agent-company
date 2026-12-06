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
  <div class="context"><span class="context-dot"></span><span>{thread ? 'IN CONVERSATION' : 'NEW CONVERSATION'} · <strong>{title}</strong></span>{#if thread}<button type="button" onclick={newConversation}>New post-it ＋</button>{/if}</div>
  <div class="input-row"><textarea bind:this={textarea!} aria-label="Message" bind:value={body} rows="2" placeholder={thread ? 'Continue the conversation…' : 'What would you like to make possible?'} maxlength="65536" onpaste={paste} onkeydown={e => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); if (!disabled && !uploading && (body.trim() || images.length)) void post(); } }}></textarea><button class="send" type="submit" aria-label="Send message" disabled={disabled || uploading || !loaded || (!body.trim() && !images.length)}>↗</button></div>
  <div class="composer-foot"><input bind:this={input!} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label="Attach images" onchange={() => { void attach([...input.files ?? []]); input.value = ''; }} /><button class="attach" type="button" aria-label="Attach an image" disabled={disabled || uploading} onclick={() => input.click()}>＋ <span>{uploading ? 'Preserving image…' : 'Image'}</span></button>{#each images as image (image.id)}<button type="button" class="image-chip" aria-label="Remove attached image" onclick={() => images = images.filter(i => i.id !== image.id)}>Image · ×</button>{/each}<span class="hint">Your words stay yours. <span>⌘ / Ctrl + Enter</span></span></div>
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
</form>
<style>
  .composer { width: min(820px, calc(100vw - 48px)); background: #fffffb; border: 1px solid #c8d0bd; border-radius: 14px; box-shadow: 0 6px 28px #3c4c3220; padding: 10px 16px 8px; }.context { display: flex; align-items: center; gap: 7px; font-size: 8px; letter-spacing: .055em; color: #879079; }.context > span:nth-child(2) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.context strong { font-weight: 600; color: #4d6346; font-size: 10px; letter-spacing: 0; }.context-dot { width: 5px; height: 5px; border-radius: 50%; background: #82976a; flex-shrink: 0; }.context button { margin-left: auto; border: 0; background: none; white-space: nowrap; padding: 3px; font-size: 9px; color: #6d805e; }.input-row { display: flex; align-items: center; gap: 12px; }textarea { border: 0; background: none; resize: none; padding: 11px 0 5px; line-height: 1.6; font-size: 13px; max-height: 200px; min-width: 0; color: #3b4c34; }textarea::placeholder { color: #a1a794; }.send { background: #4d6b42; color: #fff; font-size: 20px; border: 0; border-radius: 50%; width: 35px; height: 35px; padding: 0; flex-shrink: 0; }.send:hover { background: #34512b; }.composer-foot { display: flex; align-items: center; gap: 7px; min-height: 22px; }input { display: none; }.attach { border: 0; background: none; padding: 0; font-size: 15px; color: #88917b; }.attach span { font-size: 9px; }.hint { margin-left: auto; color: #a4aa9a; font-size: 8px; }.hint > span { margin-left: 14px; }.image-chip { font-size: 9px; padding: 2px 5px; border-color: #d8decf; }.problem { margin: 7px 0 0; font-size: 10px; color: #a15836; }
  @media (max-width: 650px) { .composer { width: calc(100vw - 16px); padding: 10px 12px; }.hint > span { display: none; }.context { font-size: 7px; }.context strong { font-size: 9px; }textarea { font-size: 14px; }.hint { font-size: 8px; } }
</style>
