<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import AnswerInput from './AnswerInput.svelte';
  import { keyboardSurface } from './keyboard.ts';
  import VirtualKeyboard from '../../vendor/overlord/web/src/VirtualKeyboard.svelte';
  import { written } from './input-status.ts';
  import { contextOf, pressed, type Draft, type ImageRef, type Outbox, type Target } from './workspace.ts';
  let { context, target, thread, outbox, upload, loadImage, label, placeholder, report = undefined, sendLabel = 'Send', wrote = () => {} }: { context: string; target: Target; thread: string | null; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string>; label: string; placeholder: string; report?: string; sendLabel?: string; wrote?: () => void } = $props();
  let body = $state('');
  let tip = $state('');
  let tipTimer: ReturnType<typeof setTimeout> | undefined;
  let longPress = false;
  function tipStart(name: string, e: PointerEvent) { if (e.pointerType !== 'touch') return; longPress = false; tipTimer = setTimeout(() => { tip = name; longPress = true; }, 500); }
  function tipEnd() { clearTimeout(tipTimer); }
  function actionClick(e: MouseEvent, action: () => void) { if (longPress) { e.preventDefault(); longPress = false; return; } tip = ''; action(); }

  let keyboardOpen = $state(false);
  let sysDock = $state(false);
  let dockTimer: ReturnType<typeof setInterval> | undefined;
  function trackDock() { const v = getComputedStyle(document.documentElement).getPropertyValue('--keyboard').trim(); sysDock = !thread && parseFloat(v) > 0; }
  function startDock() { trackDock(); stopDock(); dockTimer = setInterval(trackDock, 250); }
  function stopDock() { if (dockTimer) { clearInterval(dockTimer); dockTimer = undefined; } }
  let composing = $state('');
  let control = $state(false);
  let keyboard: VirtualKeyboard | undefined = $state();
  let editor: HTMLTextAreaElement;
  let cursorStart = 0;
  let cursorEnd = 0;
  // The composing syllable is shown inside the input at the caret, so it is never drawn away from where it will land.
  const shown = $derived(body.slice(0, cursorStart) + composing + body.slice(composing ? cursorEnd : cursorStart));
  $effect(() => { if (composing) void tick().then(() => editor.setSelectionRange(cursorStart + composing.length, cursorStart + composing.length)); });
  function resizeEditor() { if (!editor) return; editor.style.height = 'auto'; editor.style.height = `${editor.scrollHeight + editor.offsetHeight - editor.clientHeight}px`; }
  $effect(() => { const text = shown; void tick().then(() => { if (editor?.value === text) resizeEditor(); }); });
  function rememberCursor() { if (composing) return; cursorStart = editor.selectionStart; cursorEnd = editor.selectionEnd; }
  function insert(text: string) {
    if (text.includes('\x1b')) return;
    text = text.slice(0, Math.max(0, 65536 - body.length + cursorEnd - cursorStart));
    body = body.slice(0, cursorStart) + text + body.slice(cursorEnd);
    cursorStart += text.length; cursorEnd = cursorStart;
    void tick().then(() => { editor.setSelectionRange(cursorStart, cursorEnd); });
  }
  function boundary(at: number, direction: -1 | 1) {
    const starts = Array.from(new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(body), part => part.index);
    starts.push(body.length);
    return direction < 0 ? starts.filter(index => index < at).at(-1) ?? 0 : starts.find(index => index > at) ?? body.length;
  }
  function keyboardKey(key: string) {
    if (key === 'C-a') { cursorStart = 0; cursorEnd = body.length; editor.setSelectionRange(cursorStart, cursorEnd); control = false; return; }
    if (key === 'C-c' || key === 'C-x') {
      const captured = { body, start: cursorStart, end: cursorEnd };
      void navigator.clipboard.writeText(body.slice(cursorStart, cursorEnd)).then(() => {
        if (key === 'C-x' && body === captured.body && cursorStart === captured.start && cursorEnd === captured.end) insert('');
      }).catch(() => { problem = 'Clipboard access was not available.'; });
      control = false; return;
    }
    if (key === 'C-v') { void navigator.clipboard.readText().then(insert).catch(() => { problem = 'Clipboard access was not available.'; }); control = false; return; }
    if (key.startsWith('C-')) { control = false; return; }
    if (key === 'BSpace') {
      if (cursorStart === cursorEnd && cursorStart > 0) cursorStart = boundary(cursorStart, -1);
      insert('');
    } else if (key === 'Enter') insert('\n');
    else {
      const shifted = key.startsWith('S-');
      const direction = shifted ? key.slice(2) : key;
      if (!['Left', 'Right', 'Up', 'Down'].includes(direction)) return;
      const at = editor.selectionDirection === 'backward' ? cursorStart : cursorEnd;
      let next = at;
      if (direction === 'Left') next = boundary(at, -1);
      if (direction === 'Right') next = boundary(at, 1);
      if (direction === 'Up' || direction === 'Down') {
        const line = body.lastIndexOf('\n', at - 1) + 1;
        const column = at - line;
        if (direction === 'Up' && line > 0) { const previous = body.lastIndexOf('\n', line - 2) + 1; next = Math.min(line - 1, previous + column); }
        if (direction === 'Down') { const after = body.indexOf('\n', at); if (after >= 0) { const end = body.indexOf('\n', after + 1); next = Math.min(end < 0 ? body.length : end, after + 1 + column); } }
      }
      const anchor = editor.selectionDirection === 'backward' ? cursorEnd : cursorStart;
      cursorStart = shifted ? Math.min(anchor, next) : next;
      cursorEnd = shifted ? Math.max(anchor, next) : next;
      editor.setSelectionRange(cursorStart, cursorEnd, shifted && next < anchor ? 'backward' : 'forward');
    }
  }

  onDestroy(() => { loaded = false; stopDock(); keyboard?.flush(); });
  let images = $state<ImageRef[]>([]);
  let loaded = $state(false);
  let uploading = $state(false);
  let problem = $state('');
  let editing = $state('');
  let revision = $state('');
  let editComposing = $state('');
  let editInput = $state<AnswerInput>();
  let removed = $state<Draft | null>(null);
  type Held = { id: string; body: string; images: ImageRef[] };
  let keeping = $state<Held | null>(null);
  let unkept = $state('');
  let input: HTMLInputElement;
  const key = $derived(outbox.actor === 'commander' ? `ac.compose.${context}` : `ac.compose.actor.${outbox.actor}.${context}`);
  const previewed = (id: string) => outbox.outgoing.some(item => item.id === id);
  const mine = $derived(outbox.items.filter(item => contextOf(item.command) === context));
  const ready = $derived(loaded && !uploading && (!!body.trim() || !!composing || images.length > 0));
  const arriving = $derived(keeping && !previewed(keeping.id) && !outbox.items.some(item => item.id === keeping!.id) ? keeping : null);
  const total = $derived(outbox.items.length + (ready ? 1 : 0) + (arriving ? 1 : 0));
  const elsewhere = $derived(outbox.items.length - mine.length);
  onMount(() => {
    try {
      const draft = JSON.parse(localStorage.getItem(key) ?? '{}');
      const held: Held | undefined = draft.keeping;
      const writing = held && outbox.writes.get(held.id);
      if (held && writing) {
        keeping = held;
        turn = finish(held, writing);
      }
      const left = held && !writing && !previewed(held.id) && !outbox.posted(held.id) && !outbox.items.some(item => item.id === held.id) ? held : null;
      body = [left?.body, draft.body].filter(Boolean).join('\n'); images = [...left?.images ?? [], ...draft.images ?? []];
    } catch { problem = 'The saved draft is unreadable. Its original storage has been retained.'; }
    loaded = true;
    let width = 0;
    const observer = new ResizeObserver(entries => { const next = entries[0]?.contentRect.width ?? 0; if (next !== width) { width = next; resizeEditor(); } });
    observer.observe(editor);
    return () => observer.disconnect();
  });
  $effect(() => { if (!loaded) return; if (body || composing || images.length || keeping) localStorage.setItem(key, JSON.stringify({ body: body.slice(0, cursorStart) + composing + body.slice(composing ? cursorEnd : cursorStart), images, keeping: keeping ?? undefined })); else localStorage.removeItem(key); });
  // An open edit is saved before anything is sent, so sending never drops it; one that cannot be saved stops the send and says so here.
  $effect(() => { if (editing) return outbox.hold(async () => { const saved = await revise(); if (!saved) unkept = `Nothing was sent: this edit could not be saved. ${outbox.reason || 'Save or cancel it, then send again.'}`; return saved; }); });
  async function attach(files: File[]) {
    uploading = true; problem = '';
    try { for (const file of files) { if (images.length >= 8) throw new Error('A message can include up to eight images.'); images = [...images, await upload(file)]; } }
    catch (e) { problem = e instanceof Error ? e.message : String(e); }
    finally { uploading = false; }
  }
  // The text leaves the input at once and shows as being written until the workspace answers. Answers false only when it could not be kept; it then returns to the input, before anything typed since. A second press waits for the first.
  let turn: Promise<unknown> = Promise.resolve();
  function write(posting = false) {
    keyboard?.flush();
    const epoch = outbox.connection;
    const next = turn.then(() => loaded && epoch === outbox.connection && keep(posting));
    turn = next;
    return next;
  }
  async function prepareSend() {
    const kept = await write(true);
    if (kept && !ready && (!thread || matchMedia('(max-height: 500px)').matches)) keyboardOpen = false;
    return kept;
  }
  async function keep(posting: boolean) {
    if (!ready) return !uploading;
    const held = { id: crypto.randomUUID(), body, images }; const ids = images.length ? images.map(i => i.id) : undefined;
    keeping = held; body = ''; images = []; unkept = '';
    const writing = outbox.write(thread ? { operation: 'comment', thread, body: held.body, images: ids, ...(report ? { report } : {}) } : { operation: 'discuss', target, body: held.body, session: null, images: ids }, held.id, posting);
    outbox.writes.set(held.id, writing);
    try { return await finish(held, writing); }
    finally { outbox.writes.delete(held.id); }
  }
  async function finish(held: Held, writing: Promise<boolean>) {
    const kept = await writing;
    if (!loaded) return kept;
    keeping = null;
    if (kept) { removed = null; wrote(); }
    else { body = [held.body, body].filter(Boolean).join('\n'); images = [...held.images, ...images]; unkept = `The written message was not kept; it is still in its input. ${outbox.reason}`; }
    return kept;
  }
  // An emptied edit keeps the editor open: the written text is deleted only by Delete.
  async function revise() {
    editInput?.flush();
    const item = mine.find(i => i.id === editing);
    if (!item) { editing = ''; return true; }
    if (!revision.trim() && !item.command.images?.length) return false;
    unkept = '';
    if (!await outbox.revise(item.id, revision)) { if (outbox.reason) unkept = `The edit was not kept; it is still open. ${outbox.reason}`; return false; }
    editing = ''; return true;
  }
  async function remove(item: Draft) { unkept = ''; if (await outbox.remove(item.id)) removed = item; else if (outbox.reason) unkept = `The written message was not deleted. ${outbox.reason}`; }
  async function restore() { if (!removed) return; unkept = ''; if (await outbox.write($state.snapshot(removed.command))) removed = null; else unkept = `The deleted message was not restored. ${outbox.reason}`; }
  // Ctrl/⌘+Enter keeps the text as written; with Shift it also sends everything written. Escape leaves an edit, not the conversation.
  function keyed(e: KeyboardEvent, save: () => Promise<boolean>) {
    if (e.key === 'Escape' && editing && save === revise) { e.preventDefault(); editing = ''; return; }
    const action = pressed(e);
    if (action === 'nothing') return;
    e.preventDefault();
    if (action === 'send') void outbox.sendAll(save === write ? prepareSend : save);
    else void save();
  }
  function paste(e: ClipboardEvent) { const files = [...(e.clipboardData?.files ?? [])].filter(f => f.type.startsWith('image/')); if (files.length) { e.preventDefault(); void attach(files); } }
</script>
{#snippet thumb(id: string)}{#await loadImage(id)}<span class="muted">…</span>{:then url}<a href={url} target="_blank" rel="noreferrer" aria-label="Enlarge attached image"><img src={url} alt="Attached" /></a>{:catch}<span class="muted">Image unavailable</span>{/await}{/snippet}
<form class="composer" class:thread-composer={!!thread} class:board-keyboard={!thread && (keyboardOpen || sysDock)} aria-label={`${label} composer`} onfocusin={() => startDock()} onfocusout={() => { stopDock(); sysDock = false; }} onsubmit={e => { e.preventDefault(); void outbox.sendAll(prepareSend); }}>
  {#if mine.length || removed || arriving}<div class="kept-list" class:editing={!!editing}>
    {#each mine as item (item.id)}
      {@const locked = outbox.locked === item.id}
      <div class="written" role="group" aria-label="Written message">
        <p class="state">{locked ? 'Sending' : written}</p>
        {#if outbox.failures[item.id]}<p class="problem" role="alert">{outbox.failures[item.id]}</p>{/if}
        {#if editing === item.id}
          <AnswerInput bind:this={editInput} bind:value={revision} bind:composing={editComposing} label="Edit written message" placeholder="" onkeydown={e => keyed(e, revise)} />
          <div class="acts"><button type="button" disabled={!revision.trim() && !editComposing && !item.command.images?.length} onclick={() => void revise()}>Save</button><button type="button" onclick={() => { editInput?.flush(); editing = ''; }}>Cancel</button></div>
        {:else}
          <p class="prose">{item.command.body}</p>
          <div class="acts"><button type="button" disabled={locked} onclick={() => { editInput?.flush(); editing = item.id; revision = item.command.body; }}>Edit</button><button type="button" disabled={locked} onclick={() => void remove(item)}>Delete</button></div>
        {/if}
        {#if item.command.images?.length}<div class="thumbs">{#each item.command.images as id (id)}{@render thumb(id)}{/each}</div>{/if}
      </div>
    {/each}
    {#if arriving}<div class="written arriving" role="group" aria-label="Message being written"><p class="state">Writing…</p><p class="prose">{arriving.body}</p>{#if arriving.images.length}<div class="thumbs">{#each arriving.images as image (image.id)}{@render thumb(image.id)}{/each}</div>{/if}</div>{/if}
    {#if removed}<p class="undo" role="status">Written message deleted. <button type="button" onclick={() => void restore()}>Undo delete</button></p>{/if}
  </div>{/if}
  <textarea class="text" aria-label={label} bind:this={editor!} value={shown} inputmode={keyboardOpen ? "none" : "text"} oninput={e => { body = e.currentTarget.value; rememberCursor(); }} onpointerdown={e => {
    keyboard?.flush();
    if (!keyboardOpen) editor.inputMode = e.pointerType === 'touch' ? 'none' : 'text';
  }} onselect={rememberCursor} onclick={() => {
    // Moving the field under a finger before click makes the click land on the keys and blurs the editor.
    rememberCursor();
    if (editor.inputMode === 'none') keyboardOpen = true;
  }} onkeyup={rememberCursor} rows="1" {placeholder} maxlength="65536" onpaste={paste} onkeydown={e => { keyboard?.flush(); keyed(e, write); }}></textarea>
  {#if images.length}<div class="thumbs">{#each images as image (image.id)}<span class="thumb">{@render thumb(image.id)}<button type="button" class="unattach" aria-label="Remove attached image" onclick={() => images = images.filter(i => i.id !== image.id)}><span>×</span></button></span>{/each}</div>{/if}
  <div class="row">
    <input bind:this={input!} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label="Attach images" onchange={() => { void attach([...input.files ?? []]); input.value = ''; }} />
    <button class="attach" type="button" aria-label="Attach an image" title={uploading ? 'Preserving image…' : 'Attach an image'} disabled={!outbox.online || uploading} onclick={() => input.click()}><span aria-hidden="true">{uploading ? '…' : '＋'}</span></button>
    <button type="button" class="keyboard-toggle" aria-label="Toggle virtual keyboard" aria-pressed={keyboardOpen} onclick={() => { if (keyboardOpen) { keyboard?.flush(); editor.blur(); } else { rememberCursor(); editor.blur(); } keyboardOpen = !keyboardOpen; }}><svg aria-hidden="true" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.7"><rect x="2" y="5" width="20" height="14" rx="2"/><path d="M5 9h2m2 0h2m2 0h2m2 0h2M5 12h2m2 0h2m2 0h2m2 0h2M7 15h10"/></svg></button>
    <button class="write action" type="button" aria-label="Write" title="Write · Ctrl / ⌘ + Enter" disabled={!ready} onpointerdown={e => tipStart('write', e)} onpointerup={tipEnd} onpointercancel={tipEnd} onclick={e => actionClick(e, () => void write())}><span aria-hidden="true">✎</span><span class="tip" class:visible={tip === 'write'} role="tooltip">Write · Ctrl / ⌘ + Enter</span></button>
    <button class="send action" type="submit" aria-label={sendLabel} title={`Send ${total} · Ctrl / ⌘ + Shift + Enter${elsewhere ? ` · ${elsewhere} on other post-its` : ''}`} disabled={!outbox.online || outbox.sending || uploading || !loaded || !total} onpointerdown={e => tipStart('send', e)} onpointerup={tipEnd} onpointercancel={tipEnd} onclick={e => { if (longPress) { e.preventDefault(); longPress = false; } else tip = ''; }}><span aria-hidden="true">➤{#if total > 1}<sup>{total}</sup>{/if}</span><span class="tip" class:visible={tip === 'send'} role="tooltip">Send {total} · Ctrl / ⌘ + Shift + Enter{#if elsewhere} · {elsewhere} on other post-its{/if}</span></button>
  </div>
  {#if unkept}<p class="problem" role="status">{unkept}</p>{/if}
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  {#if keyboardOpen}
    <div {@attach keyboardSurface}><VirtualKeyboard bind:this={keyboard} disabled={false} {control} oncontrol={() => control = !control} oncopy={() => { void navigator.clipboard.writeText(body.slice(cursorStart, cursorEnd)); }} onpaste={() => { void navigator.clipboard.readText().then(text => { if (text) insert(text); else if (images.length) problem = 'The clipboard was empty, so nothing was pasted.'; }).catch(() => { problem = 'Clipboard access was not available.'; }); }} onhide={() => { keyboard?.flush(); keyboardOpen = false; editor.blur(); }} ontext={insert} onkey={keyboardKey} oncompose={(value: string) => composing = value} /></div>
  {/if}
</form>
<style>
  @media (pointer: fine) { button.keyboard-toggle[aria-pressed="false"] { display: none; } }

  .composer { position: relative; z-index: 3; background: var(--row); padding: 8px; display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; gap: var(--g2); border-top: 1px solid var(--line); }
  /* What is written scrolls above the input, so a long written message never pushes the input out of view. */
  .kept-list { background: var(--row); display: grid; gap: var(--g2); max-height: min(190px, calc(var(--visible-height, 100dvh) * .22)); overflow-y: auto; overscroll-behavior: contain; }
  .kept-list.editing { max-height: min(520px, calc(var(--visible-height, 100dvh) * .7)); }
  .thread-composer :global(.vkb) { padding-bottom: 0; }
  .thread-composer .kept-list { position: absolute; bottom: 100%; left: 0; right: 0; z-index: 2; }
  .written { border: 1px dashed var(--fg); border-radius: var(--r-l); background: var(--bg); padding: 6px 8px; }.state { margin: 0; font-size: var(--fs-meta); font-weight: 600; color: var(--fg); text-decoration: underline; }.written .prose { margin: 2px 0; font-size: var(--fs-body); }.arriving .prose { color: var(--dim); }
  .acts { display: flex; gap: var(--g2); }.acts button, .undo button { font-size: var(--fs-ui); padding: 1px 8px; }.written :global(textarea) { min-height: 60px; font-size: var(--fs-read); margin: 4px 0; }.undo { margin: 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  .row { display: flex; gap: var(--g2); align-items: stretch; justify-content: flex-end; }.attach { margin-right: auto; }
  .text { min-width: 0; min-height: 42px; max-height: min(168px, calc(var(--visible-height, 100dvh) * .22)); field-sizing: content; resize: none; font-size: var(--fs-read); line-height: 1.4; padding: 9px 10px; }
  .send, .attach, .write { min-height: 42px; min-width: var(--tap); line-height: 1.15; }.attach { padding: 0 6px; font-size: var(--fs-title); color: var(--fg-muted); }.write, .send { padding: 2px 12px; font-size: var(--fs-body); }.send { font-weight: 700; box-shadow: inset 0 0 0 2px var(--fg); } .action { position: relative; font-size: 20px; } .tip { display: none; position: absolute; bottom: calc(100% + 6px); right: 0; width: max-content; max-width: 80vw; padding: 5px 8px; background: var(--fg); color: var(--bg); font-size: var(--fs-ui); z-index: 10; } .action:focus-visible .tip, .tip.visible { display: block; }.send:hover { background: var(--surface-hi); }
  @media (max-height: 500px) and (pointer: coarse) {
    .board-keyboard :global(.vkb) { --kh: 44px; --kf: 16px; --khint: 9px; padding-bottom: var(--sb); }
  }
  @media (hover: hover) { .action:enabled:hover .tip { display: block; } .composer:has(textarea:focus) .action:hover .tip:not(.visible) { display: none; } }
  input { display: none; }.thumbs { display: flex; flex-wrap: wrap; gap: var(--g2); align-items: end; max-height: 90px; overflow-y: auto; padding: 11px 11px 0 0; }.thumbs img { display: block; width: 56px; height: 56px; object-fit: cover; border: 1px solid var(--line-strong); border-radius: var(--r-s); }.thumb { position: relative; display: block; }.unattach { position: absolute; top: -11px; right: -11px; width: 44px; height: 44px; padding: 0; display: flex; justify-content: center; align-items: center; background: transparent; }.unattach span { width: 22px; height: 22px; line-height: 22px; font-size: 16px; border-radius: 50%; background: var(--bg); }.problem { margin: 0; font-size: var(--fs-body); color: var(--err); }
  @media (max-width: 650px), (pointer: coarse) { .text, .written :global(textarea) { font-size: var(--fs-input); } }
  @media (max-width: 650px), (pointer: coarse) { .board-keyboard { position: fixed; z-index: 25; left: 0; right: 0; bottom: var(--keyboard, 0px); max-height: var(--visible-height, 100dvh); overflow-y: auto; } .acts button, .undo button, .unattach, .send, .attach, .write, .row > button { min-height: var(--tap); min-width: var(--tap); }.text { min-height: var(--tap); }.acts { gap: var(--g4); } }
</style>
