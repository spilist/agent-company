<script lang="ts">
  import { type Snippet, onMount, onDestroy, tick } from 'svelte';
  import AnswerInput from './AnswerInput.svelte';
  import { keyboardDock, keyboardSurface } from './keyboard.svelte.ts';
  import HideKeyboard from './HideKeyboard.svelte';
  import VirtualKeyboard from '../../vendor/overlord/web/src/VirtualKeyboard.svelte';
  import { written } from './input-status.ts';
  import Notice from './Notice.svelte';
  import { noticeInput } from './noticeInput.ts';
  import { attachments, contextOf, pressed, type Draft, type ImageRef, type Outbox, type Target } from './workspace.ts';
  let { recovery, context, target, thread, outbox, upload, loadImage, label, placeholder, report = undefined, sendLabel = 'Send', wrote = () => {}, grouped = false }: { recovery?: Snippet; context: string; target: Target; thread: string | null; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string>; label: string; placeholder: string; report?: string; sendLabel?: string; wrote?: () => void; grouped?: boolean } = $props();
  let body = $state('');
  import { browserTimings } from './browserTimings.svelte.ts';
  const timings = browserTimings();
  function edit(start?: number) {
    if (thread) timings?.measure('comment', start, editor);
  }
  const dock = keyboardDock();
  const keyboardOpen = $derived(dock.current?.flush === finishInput);
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  let held = false;
  function press(e: PointerEvent) {
    release();
    held = false;
    if (e.pointerType === 'touch') holdTimer = setTimeout(() => held = true, 500);
  }
  function release() { clearTimeout(holdTimer); }
  function activate(e: MouseEvent, action?: () => void) {
    if (held) e.preventDefault();
    else action?.();
    held = false;
  }
  let composing = $state('');
  let control = $state(false);
  let keyboard: VirtualKeyboard | undefined = $state();
  let editor: HTMLTextAreaElement;
  let cursorStart = 0;
  let cursorEnd = 0;
  const shown = $derived(composing ? body.slice(0, cursorStart) + composing + body.slice(cursorEnd) : body);
  let touch = false;
  let inline = '';
  let direction: HTMLTextAreaElement['selectionDirection'] = 'none';
  function rememberCursor() {
    if (!editor || inline) return;
    cursorStart = editor.selectionStart;
    cursorEnd = editor.selectionEnd;
    direction = editor.selectionDirection;
  }

  // Only the pending range differs from the draft. A cancelled contact restores the selected text.
  function display(text: string) {
    if (inline === text || !editor) return;
    if (text) edit();
    const end = inline ? cursorStart + inline.length : cursorEnd;
    editor.setRangeText(text || body.slice(cursorStart, cursorEnd), cursorStart, end, 'end');
    inline = text;
    if (text) followEnd();
    if (!text) editor.setSelectionRange(cursorStart, cursorEnd, direction);
  }
  function limited(text: string) {
    return text.slice(0, Math.max(0, editor.maxLength - body.length + cursorEnd - cursorStart));
  }
  function preview(text: string | null) {
    if (!editor) return;
    if (text && document.activeElement !== editor) editor.focus({ preventScroll: true });
    display(text === null ? composing : limited(text));
  }
  function compose(text: string) {
    if (!editor || composing === text) return;
    composing = limited(text);
    if (composing) noticeInput();
    display(composing);
  }
  function insert(text: string) {
    if (text.includes('\x1b') || !editor) return;
    text = limited(text);
    if (!text || text !== inline) {
      if (text || inline || cursorStart !== cursorEnd) edit();
      editor.setRangeText(text, cursorStart, inline ? cursorStart + inline.length : cursorEnd, 'end');
    }
    if (text) followEnd();
    body = editor.value;
    composing = inline = '';
    rememberCursor();
    noticeInput();
  }
  function finishInput() {
    keyboard?.clearActiveChars();
    keyboard?.flush();
  }
  function toggleKeyboard() {
    if (keyboardOpen) { finishInput(); dock.release(finishInput); editor.blur(); }
    else {
      rememberCursor();
      dock.show({ editor, flush: finishInput, keys, composer: !report });
      if (report) void tick().then(() => editor?.scrollIntoView({ block: 'center' }));
    }
  }
  function followEnd() {
    if (editor.selectionEnd === editor.textLength) editor.scrollTop = editor.scrollHeight;
  }
  function grow(node: HTMLTextAreaElement, _value: string) {
    const automatic = CSS.supports('field-sizing: content');
    function resize() {
      if (automatic) return;
      node.style.height = 'auto';
      node.style.height = `${node.scrollHeight + node.offsetHeight - node.clientHeight}px`;
    }
    let width = 0;
    const observer = new ResizeObserver(([entry]) => {
      if (entry && entry.contentRect.width !== width) { width = entry.contentRect.width; resize(); }
      if (keyboardOpen && editor) followEnd();
    });
    observer.observe(node);
    return { update: resize, destroy: () => observer.disconnect() };
  }
  const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
  function boundary(at: number, direction: -1 | 1) {
    const part = graphemes.segment(body).containing(direction < 0 ? at - 1 : at);
    if (!part) return direction < 0 ? 0 : body.length;
    return direction < 0 ? part.index : part.index + part.segment.length;
  }
  function keyboardKey(key: string) {
    display(composing);
    if (key === 'C-a') { cursorStart = 0; cursorEnd = body.length; editor.setSelectionRange(cursorStart, cursorEnd); control = false; return; }
    if (key === 'C-c' || key === 'C-x') {
      const captured = { body, start: cursorStart, end: cursorEnd };
      void navigator.clipboard.writeText(body.slice(cursorStart, cursorEnd)).then(() => {
        if (key === 'C-x' && body === captured.body && cursorStart === captured.start && cursorEnd === captured.end) insert('');
      }).catch(clipboardError);
      control = false; return;
    }
    if (key === 'C-v') { void navigator.clipboard.readText().then(text => { if (text) insert(text); else clipboardEmpty(); }).catch(clipboardError); control = false; return; }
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

  onDestroy(() => { loaded = false; dock.release(finishInput); release(); flushDraft(); });
  let images = $state<ImageRef[]>([]);
  let loaded = $state(false);
  let uploading = $state(false);
  let draftProblem = $state('');
  let uploadProblem = $state('');
  let clipboardProblem = $state(''), clipboardRevision = $state(0);
  function clipboardError() { clipboardProblem = 'Clipboard access was not available.'; clipboardRevision++; }
  function clipboardEmpty() { clipboardProblem = 'The clipboard was empty, so nothing was pasted.'; clipboardRevision++; }
  let uploadTotal = $state(0), uploadIndex = $state(0);
  let editing = $state('');
  let revision = $state('');
  let editComposing = $state('');
  let editInput = $state<AnswerInput>();
  let removed = $state<Draft | null>(null);
  let removedRevision = $state(0);
  type Held = { id: string; body: string; images: ImageRef[] };
  let keeping = $state<Held | null>(null);
  let unkept = $state('');
  let input: HTMLInputElement;
  const conversationDraft = $derived(Boolean(thread));
  const key = $derived(outbox.actor === 'commander' ? `ac.compose.${context}` : `ac.compose.actor.${outbox.actor}.${context}`);
  const previewed = (id: string) => outbox.outgoing.some(item => item.id === id);
  const mine = $derived(outbox.items.filter(item => contextOf(item.command) === context));
  const ready = $derived(loaded && !uploading && (!!body.trim() || !!composing || images.length > 0));
  const arriving = $derived(keeping && !previewed(keeping.id) && !outbox.items.some(item => item.id === keeping!.id) ? keeping : null);
  const total = $derived(outbox.items.length + (ready ? 1 : 0) + (arriving ? 1 : 0));
  const elsewhere = $derived(outbox.items.length - mine.length);
  const hint = $props.id();
  const writeHint = 'Write · Ctrl / ⌘ + Enter';
  const sendHint = $derived(`Send ${total} · Ctrl / ⌘ + Shift + Enter${elsewhere ? ` · ${elsewhere} on other post-its` : ''}`);
  // What this editor restored and the record it last read or wrote, kept until the editor is edited.
  let restored: { key: string; body: string; images: ImageRef[]; keeping: Held | null; original: string | null } | undefined;
  let resumed: Held | null = null;
  onMount(() => {
    let original: string | null = null;
    try {
      const raw = localStorage.getItem(key);
      const draft = JSON.parse(raw ?? '{}');
      const held: Held | undefined = draft.keeping;
      // Decode before exposing any part of the draft or resuming an in-flight write.
      if ((held && !Array.isArray(held.images)) || (draft.images !== undefined && !Array.isArray(draft.images))) throw new Error('Invalid draft images');
      const writing = held && outbox.writes.get(held.id);
      const left = held && !writing && !previewed(held.id) && !outbox.posted(held.id) && !outbox.items.some(item => item.id === held.id) ? held : null;
      const text = [left?.body, draft.body].filter(Boolean).join('\n');
      const files = [...left?.images ?? [], ...draft.images ?? []];
      body = text;
      images = files;
      if (held) original = raw;
      if (held && writing) {
        keeping = held;
        resumed = held;
        turn = finish(held, writing);
      }
    } catch { draftProblem = 'The saved draft is unreadable. Its original storage has been retained.'; }
    // Opening an editor must not write a stale read over another tab's newer draft.
    restored = { key, body, images, keeping, original };
    loaded = true;
  });
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let previousKeep: typeof keeping;
  let pendingSave: (() => void) | undefined;
  function flushDraft() {
    clearTimeout(saveTimer);
    saveTimer = undefined;
    pendingSave?.();
    pendingSave = undefined;
  }
  $effect(() => {
    if (!loaded) return;
    // Keyboard teardown clears the live syllable before the parent is destroyed.
    const storage = key;
    const draft = { body: shown, images, keeping: keeping ?? undefined };
    const empty = !draft.body && !draft.images.length && !draft.keeping;
    const initial = restored;
    const unchanged = initial?.key === storage && initial.body === draft.body && initial.images === images && initial.keeping === keeping;
    if (!unchanged) restored = undefined;
    if (unchanged && initial.original === null) { previousKeep = keeping; return; }
    pendingSave = () => {
      // Only normalize or remove a recovered write while its original record remains.
      if (unchanged) {
        try { if (localStorage.getItem(storage) !== initial.original) return; }
        catch { return; }
      }
      const record = empty ? null : JSON.stringify(draft);
      if (record === null) localStorage.removeItem(storage);
      else localStorage.setItem(storage, record);
      if (unchanged) initial.original = record;
    };
    if (!conversationDraft || empty || keeping !== previousKeep) flushDraft();
    else saveTimer ??= setTimeout(flushDraft, 180);
    previousKeep = keeping;
  });
  // An open edit is saved before anything is sent, so sending never drops it; one that cannot be saved stops the send and says so here.
  $effect(() => { if (editing) return outbox.hold(async () => { const saved = await revise(); if (!saved) unkept = `Nothing was sent: this edit could not be saved. ${outbox.reason || 'Save or cancel it, then send again.'}`; return saved; }); });
  async function attach(files: File[]) {
    uploading = true; uploadProblem = ''; uploadTotal = files.length; uploadIndex = 0;
    try { for (const file of files) { uploadIndex += 1; if (images.length >= 8) throw new Error('A message can include up to eight images.'); const image = await upload(file); images = [...images, image]; } }
    catch (e) { uploadProblem = e instanceof Error ? e.message : String(e); }
    finally { uploading = false; uploadTotal = 0; uploadIndex = 0; }
  }
  // The text leaves the input at once and shows as being written until the workspace answers. Answers false only when it could not be kept; it then returns to the input, before anything typed since. A second press waits for the first.
  let turn: Promise<unknown> = Promise.resolve();
  function write(posting = false) {
    finishInput();
    const epoch = outbox.connection;
    const next = turn.then(() => loaded && epoch === outbox.connection && keep(posting));
    turn = next;
    return next;
  }
  async function prepareSend() {
    const kept = await write(true);
    if (kept && !ready && (!thread || matchMedia('(max-height: 500px)').matches)) dock.release(finishInput);
    return kept;
  }
  async function keep(posting: boolean) {
    if (!ready) return !uploading;
    const held = { id: crypto.randomUUID(), body, images }; const files = attachments(images);
    keeping = held; cursorStart = cursorEnd = 0; body = ''; images = []; unkept = '';
    const writing = outbox.write(thread ? { operation: 'comment', thread, body: held.body, ...files, ...(report ? { report } : {}) } : { operation: 'discuss', target, body: held.body, session: null, ...files }, held.id, posting);
    outbox.writes.set(held.id, writing);
    try { return await finish(held, writing); }
    finally { outbox.writes.delete(held.id); }
  }
  async function finish(held: Held, writing: Promise<boolean>) {
    const kept = await writing;
    if (!loaded) return kept;
    keeping = null;
    if (kept) { removed = null; wrote(); }
    else {
      keyboard?.clearActiveChars();
      const prefix = held.body && shown ? held.body + '\n' : held.body;
      cursorStart += prefix.length;
      cursorEnd += prefix.length;
      body = prefix + body;
      if (editor) {
        editor.setRangeText(prefix, 0, 0);
        editor.setSelectionRange(cursorStart + inline.length, (inline ? cursorStart : cursorEnd) + inline.length, direction);
      }
      images = [...held.images, ...images];
      unkept = `The written message was not kept; it is still in its input. ${outbox.reason}`;
    }
    // Settling a Write resumed by an unedited editor is still restoration, so it keeps the same check.
    if (resumed === held) { if (restored) Object.assign(restored, { body: shown, images, keeping }); resumed = null; }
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
  async function remove(item: Draft) { unkept = ''; if (await outbox.remove(item.id)) { removed = item; removedRevision += 1; } else if (outbox.reason) unkept = `The written message was not deleted. ${outbox.reason}`; }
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
  function paste(e: ClipboardEvent) { const files = [...(e.clipboardData?.files ?? [])].filter(f => f.type.startsWith('image/')); if (files.length) { e.preventDefault(); void attach(files); } else if (!(e.clipboardData?.getData('text') ?? '')) clipboardEmpty(); }
</script>
<svelte:window onpagehide={flushDraft} />
<svelte:document onvisibilitychange={() => { if (document.hidden) flushDraft(); }} />
{#snippet thumb(id: string)}{#await loadImage(id)}<span class="muted">…</span>{:then url}<a href={url} target="_blank" rel="noreferrer" aria-label="Enlarge attached image"><img src={url} alt="Attached" /></a>{:catch}<Notice id="image-unavailable-inline" tag="span" class="muted">Image unavailable</Notice>{/await}{/snippet}
{#snippet pendingImages()}
  {#if images.length}<div class="thumbs">{#each images as image, index}<span class="thumb">{@render thumb(image.id)}<button type="button" class="unattach" aria-label="Remove attached image" onclick={() => images = images.filter((_, i) => i !== index)}><span>×</span></button></span>{/each}</div>{/if}
{/snippet}
<form class="composer" class:keyboard-open={keyboardOpen} class:thread-composer={!!thread} class:board-keyboard={!thread && keyboardOpen} aria-label={`${label} composer`} onsubmit={e => { e.preventDefault(); void outbox.sendAll(prepareSend); }}>
  {#if mine.length || removed || arriving}<div class="kept-list" class:editing={!!editing}>
    {#each mine as item (item.id)}
      {@const locked = outbox.locked === item.id}
      <div class="written" role="group" aria-label="Written message">
        <p class="state">{locked ? 'Sending' : written}</p>
        {#if outbox.failures[item.id]}<Notice id="composer-outbox-failure" class="problem">{outbox.failures[item.id]}</Notice>{/if}
        {#if editing === item.id}
          <AnswerInput bind:this={editInput} bind:value={revision} bind:composing={editComposing} label="Edit written message" placeholder="" onkeydown={e => keyed(e, revise)} />
          <div class="acts"><button type="button" disabled={!revision.trim() && !editComposing && !item.command.images?.length} onclick={() => void revise()}>Save</button><button type="button" onclick={() => { editInput?.flush(); editing = ''; }}>Cancel</button></div>
        {:else}
          <p class="prose">{item.command.body}</p>
          <div class="acts"><button type="button" disabled={locked} onclick={() => { editInput?.flush(); editing = item.id; revision = item.command.body; }}>Edit</button><button type="button" disabled={locked} onclick={() => void remove(item)}>Delete</button></div>
        {/if}
        {#if item.command.images?.length}<div class="thumbs">{#each item.command.images as id}{@render thumb(id)}{/each}</div>{/if}
      </div>
    {/each}
    {#if arriving}<div class="written arriving" role="group" aria-label="Message being written"><p class="state">Writing…</p><p class="prose">{arriving.body}</p>{#if arriving.images.length}<div class="thumbs">{#each arriving.images as image}{@render thumb(image.id)}{/each}</div>{/if}</div>{/if}
    {#if removed}<Notice id="composer-removed" class="undo" revision={removedRevision} onclear={() => removed = null}>Written message deleted. <button type="button" onclick={() => void restore()}>Undo delete</button></Notice>{/if}
  </div>{/if}
  {@render recovery?.()}
  <textarea class="text" aria-label={label} bind:this={editor!} value={shown} use:grow={shown} inputmode={keyboardOpen ? "none" : "text"}
    onbeforeinput={finishInput} oninput={e => { if (e.isTrusted) edit(e.timeStamp); body = e.currentTarget.value; rememberCursor(); }}
    onpointerdown={e => {
      finishInput();
      touch = e.pointerType === 'touch';
      if (touch) editor.inputMode = 'none';
    }}
    onselect={rememberCursor} onclick={() => {
      rememberCursor();
      if (touch && !keyboardOpen) toggleKeyboard();
    }} onkeyup={rememberCursor} rows="1" {placeholder} maxlength="65536" onpaste={paste}
    onkeydown={e => { finishInput(); keyed(e, write); }}></textarea>
  {#if uploading}<Notice id="composer-uploading" class="composer-uploading">Uploading image {uploadIndex} of {uploadTotal}…</Notice>{/if}
  {#if !grouped || keyboardOpen}{@render pendingImages()}{/if}
  <div class="row">
    <input bind:this={input!} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label="Attach images" onchange={() => { void attach([...input.files ?? []]); input.value = ''; }} />
    <button class="attach" type="button" aria-label="Attach an image" title={uploading ? 'Uploading image…' : 'Attach an image'} disabled={!outbox.online || uploading} onclick={() => input.click()}><span aria-hidden="true">{#if uploading}…{:else}{#if !grouped}+{:else}<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14M5 12h14"/></svg>{/if}{/if}</span></button>
    {#if keyboardOpen}<HideKeyboard onclick={toggleKeyboard} />{/if}
    <button class="write action" type="button" aria-label="Write" aria-describedby={hint + "-write"} disabled={!ready}
      onpointerdown={press} onpointerup={release} onpointercancel={release} onclick={e => activate(e, () => void write())}>
      <span aria-hidden="true">{#if !grouped}✎{:else}<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 5l5 5M4 20l4-1L20 7a2 2 0 0 0-4-4L4 15z"/></svg>{/if}</span><span id={hint + "-write"} class="tip" role="tooltip">{writeHint}</span>
    </button>
    <button class="send action" type="submit" aria-label={sendLabel} aria-describedby={hint + "-send"} disabled={!outbox.online || outbox.sending || uploading || !loaded || !total}
      onpointerdown={press} onpointerup={release} onpointercancel={release} onclick={e => activate(e)}>
      <span aria-hidden="true">{#if !grouped}➤{:else}<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20V4m-7 7 7-7 7 7"/></svg>{/if}{#if total > 1}<sup>{total}</sup>{/if}</span><span id={hint + "-send"} class="tip" role="tooltip">{sendHint}</span>
    </button>
  </div>
  {#if grouped && !keyboardOpen}{@render pendingImages()}{/if}
  {#if unkept}<Notice id="composer-unkept" class="problem">{unkept}</Notice>{/if}
  {#if draftProblem}<Notice id="composer-draft-unreadable" class="problem" onclear={() => draftProblem = ''}>{draftProblem}</Notice>{/if}
  {#if uploadProblem}<Notice id="composer-upload" class="problem">{uploadProblem}</Notice>{/if}
  {#if clipboardProblem}<Notice id="composer-clipboard" class="problem" revision={clipboardRevision} onclear={() => clipboardProblem = ''}>{clipboardProblem}</Notice>{/if}
  {#if keyboardOpen && dock.host === 'local'}{@render keys()}{/if}
</form>
{#snippet keys()}
    <div {@attach keyboardSurface}><VirtualKeyboard bind:this={keyboard} disabled={false} {control} oncontrol={() => control = !control} oncopy={() => { void navigator.clipboard.writeText(body.slice(cursorStart, cursorEnd)).catch(clipboardError); }} onpaste={() => { void navigator.clipboard.readText().then(text => { if (text) insert(text); else clipboardEmpty(); }).catch(clipboardError); }} onhide={toggleKeyboard} ontext={insert} onkey={keyboardKey} oncompose={compose} onpreview={thread ? preview : undefined} /></div>
{/snippet}
<style>
  .composer { position: relative; z-index: 3; padding: var(--g3) var(--g5); display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; gap: var(--g2); border-top: 1px solid var(--line); }
  :global(.board-stack) > .composer { padding: 0; border: 0; }
  :global(.board-stack) > .composer:not(.board-keyboard) {
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: end;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-l);
    padding: var(--g1);
    gap: var(--g1);
  }
  :global(.board-stack) > .composer:not(.board-keyboard):focus-within { border-color: var(--fg); }
  :global(.board-stack) > .composer:not(.board-keyboard) > :not(.text, .row) { grid-column: 1 / -1; }
  :global(.board-stack) > .composer:not(.board-keyboard) .text { padding-inline: var(--g2) 0; border: 0; background: transparent; }
  :global(.board-stack) > .composer .row { gap: var(--g0); align-items: end; }
  /* The controls share the first line with the input, so their hints open below them, inside the page. */
  :global(.board-stack) > .composer:not(.board-keyboard) .tip { bottom: auto; top: calc(100% + 6px); }
  /* Every control of the row, Hide keyboard included, is a square icon; with the keyboard open they stay together at the end. */
  :global(.board-stack) > .composer .row > :global(button) { padding: 0; min-height: var(--tap); }
  :global(.board-stack) > .composer .row > :global(button:not(.send)) { background: transparent; }
  :global(.board-stack) > .composer .attach { margin-right: 0; }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) { :global(.board-stack) > .composer .row > :global(button:not(.send):hover) { background: var(--surface-hi); } }
  :global(.board-stack) > .composer .send { box-shadow: none; border-radius: 50%; background: var(--fg); color: var(--bg); }
  :global(.board-stack) > .composer .send:disabled { background: var(--surface); color: var(--dim); opacity: 1; }
  :global(.board-stack) > .composer .send:disabled svg { opacity: var(--off); }
  :global(.board-stack) > .composer:not(.board-keyboard):has(.text:focus-visible) { outline: 2px solid var(--fg); }
  :global(.board-stack) > .composer:not(.board-keyboard) .text:focus-visible { outline: 0; }
  .row svg { vertical-align: middle; }
  /* What is written scrolls above the input, so a long written message never pushes the input out of view. */
  .kept-list { display: grid; gap: var(--g2); max-height: min(190px, calc(var(--app-height, 100dvh) * .22)); overflow-y: auto; overscroll-behavior: contain; }
  .kept-list.editing { max-height: min(520px, calc(var(--app-height, 100dvh) * .7)); }
  .thread-composer :global(.vkb) { padding-bottom: 0; }
  .board-keyboard :global(.vkb) { padding-bottom: var(--space-inset); }
  @media (max-width: 899px) {
    .thread-composer:has(.kept-list :global(.keyboard-open)) .kept-list { position: static; max-height: min(240px, calc(var(--app-height, 100dvh) * .32)); }
    .thread-composer:has(.kept-list :global(.keyboard-open)) > :is(.text, .row, .thumbs) { display: none; }
    .thread-composer.keyboard-open > .thumbs { min-height: calc(var(--width-thumb) + var(--space-thumb)); }
    .thread-composer .kept-list.editing, .thread-composer.keyboard-open .kept-list { position: static; min-height: var(--tap); max-height: min(190px, calc(var(--app-height, 100dvh) * .22)); }
  }
  .thread-composer .kept-list { background: var(--bg); position: absolute; bottom: 100%; left: 0; right: 0; z-index: 2; }
  .written { border: 1px dashed var(--fg); border-radius: var(--r-l); background: var(--bg); padding: var(--g2) var(--g3); }.state { margin: 0; font-size: var(--fs-meta); font-weight: 600; color: var(--fg); text-decoration: underline; }.written .prose { margin: var(--g0) 0; font-size: var(--fs-body); }.arriving .prose { color: var(--dim); }
  .acts { display: flex; gap: var(--g2); }.acts button, :global(.undo) button { font-size: var(--fs-ui); padding: var(--space-hairline) var(--g3); }.written :global(textarea) { min-height: 60px; font-size: var(--fs-read); margin: var(--g1) 0; }:global(.undo) { padding: 0 var(--g5); margin: 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  .row { display: flex; gap: var(--g2); align-items: stretch; justify-content: flex-end; }.attach { margin-right: auto; }
  .text { min-width: 0; min-height: 42px; max-height: min(168px, calc(var(--app-height, 100dvh) * .22)); field-sizing: content; resize: none; font-size: var(--fs-read); line-height: 1.4; padding: var(--g4); }
  .send, .attach, .write { min-height: 42px; min-width: var(--tap); line-height: 1.15; }.attach { padding: 0 var(--g2); font-size: var(--fs-title); color: var(--fg-muted); }.write, .send { padding: var(--g0) var(--g5); font-size: var(--fs-body); }.send { font-weight: 700; box-shadow: inset 0 0 0 2px var(--fg); } .action { position: relative; font-size: 20px; } .tip { display: none; position: absolute; bottom: calc(100% + 6px); right: 0; width: max-content; max-width: var(--width-tip); padding: var(--g2) var(--g3); background: var(--fg); color: var(--bg); font-size: var(--fs-ui); z-index: 10; }
  input { display: none; }.thumbs { display: flex; flex-wrap: wrap; gap: var(--g2); align-items: end; max-height: 90px; overflow-y: auto; padding: var(--space-thumb) var(--space-thumb) 0 0; }.thumbs a:focus-visible { display: block; outline-offset: -2px; }.thumbs img { display: block; width: var(--width-thumb); height: 56px; object-fit: cover; border: 1px solid var(--line-strong); border-radius: var(--r-s); }.thumb { position: relative; display: block; }.unattach { position: absolute; top: calc(-1 * var(--space-thumb)); right: calc(-1 * var(--space-thumb)); width: var(--tap); height: 44px; padding: 0; display: flex; justify-content: center; align-items: center; background: transparent; }.unattach span { width: var(--width-dismiss); height: 22px; line-height: 22px; font-size: 16px; border-radius: 50%; background: var(--bg); }:global(.problem) { margin: 0; font-size: var(--fs-body); color: var(--err); }:global(.composer-uploading) { margin: 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  @media (max-height: 740px) and (max-width: 899px) {
    .composer.keyboard-open:has(> .thumbs) { grid-template-columns: minmax(0, 1fr) calc(var(--width-thumb) + var(--space-thumb)); }
    .composer.keyboard-open > :not(.text, .thumbs) { grid-column: 1 / -1; }
  }
  @media (max-height: 500px) and (min-width: 651px) and (max-width: 899px) {
    .composer.keyboard-open { grid-template-columns: minmax(0, 1fr) auto; }
    .composer.keyboard-open:has(> .thumbs) { grid-template-columns: minmax(0, 1fr) calc(var(--width-thumb) + var(--space-thumb)) auto; }
    .composer.keyboard-open > .row { grid-column: -2; }
  }
  @media (max-height: 500px) and (pointer: coarse) {
    .board-keyboard :global(.vkb) { --kh: 44px; --kf: 16px; --khint: 9px; }
  }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) {
    .action:enabled:hover .tip, .action:focus-visible .tip { display: block; }
    .composer:has(textarea:focus) .action:hover .tip { display: none; }
  }
  @media (max-width: 650px), (pointer: coarse) { .text, .written :global(textarea) { font-size: var(--fs-input); } }
  /* Docked above the system keyboard, the request field is a bar with only a top edge; :has(.text) outranks the grouped field's focus outline. */
  @media (max-width: 650px), (pointer: coarse) { :global(body.kb .board-stack) > .composer:not(.thread-composer):focus-within:has(.text) { border-width: 1px 0 0; border-color: var(--line); border-radius: 0; outline: 0; } }
  @media (max-width: 650px), (pointer: coarse) { .composer.board-keyboard, :global(body.kb) .composer:not(.thread-composer):focus-within { padding: var(--g3) var(--g5); border-top: 1px solid var(--line); background: var(--bg); position: fixed; z-index: 25; left: 0; right: 0; bottom: 0; max-height: 100%; overflow-y: auto; } .acts button, :global(.undo) button, .unattach, .send, .attach, .write, .row > button { min-height: var(--tap); min-width: var(--tap); }.text { min-height: var(--tap); }.acts { gap: var(--g4); } }
</style>
