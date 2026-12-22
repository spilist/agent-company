<script lang="ts">
  import { type Snippet, onDestroy, tick, untrack } from 'svelte';
  import AnswerInput from './AnswerInput.svelte';
  import ComposerFrame from './ComposerFrame.svelte';
  import { keyboardDock, keyboardSurface } from './keyboard.svelte.ts';
  import HideKeyboard from './HideKeyboard.svelte';
  import VirtualKeyboard from '../../vendor/overlord/web/src/VirtualKeyboard.svelte';
  import { written } from './input-status.ts';
  import Notice from './Notice.svelte';
  import { noticeInput } from './noticeInput.ts';
  import { attach as arrive, composeKey, giveBack, keep as store, read, receive, record, recorded, uploads, words as wordsOf, type Held } from './drafts.svelte.ts';
  import { answerTarget, type AnswerTarget } from './answer-target.svelte.ts';
  import { attachments, contextOf, pressed, type Draft, type ImageRef, type Outbox, type Target } from './workspace.ts';
  let { recovery, decision, context, target, thread, outbox, upload: put, loadImage, label, placeholder, grouped = false }: { recovery?: Snippet; decision?: AnswerTarget; context: string; target: Target; thread: string | null; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string>; label: string; placeholder: string; grouped?: boolean } = $props();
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
      dock.show({ editor, flush: finishInput, keys, composer: true });
    }
  }
  const around = answerTarget();
  const settling = $derived(!!around?.settling);
  const replying = $derived(decision?.report ?? ''), answering = $derived(replying ? '' : decision?.id ?? '');
  const over = $derived(decision?.closed && (decision.question?.state === 'answered' ? 'Answered' : 'Closed'));
  $effect(() => { if (decision) decision.typing = keyboardOpen && !!answering; });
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

  onDestroy(() => { loaded = false; dock.release(finishInput); release(); flushDraft(); detach(); });
  let images = $state<ImageRef[]>([]);
  let loaded = $state(false);
  let draftProblem = $state('');
  let clipboardProblem = $state(''), clipboardRevision = $state(0);
  function clipboardError() { clipboardProblem = 'Clipboard access was not available.'; clipboardRevision++; }
  function clipboardEmpty() { clipboardProblem = 'The clipboard was empty, so nothing was pasted.'; clipboardRevision++; }
  let editing = $state('');
  let revision = $state('');
  let editComposing = $state('');
  let editInput = $state<AnswerInput>();
  let removed = $state<Draft | null>(null);
  let removedRevision = $state(0);
  let keeping = $state<Held | null>(null);
  let unkept = $state(''), failed = $state('');
  let input: HTMLInputElement;
  const conversationDraft = $derived(Boolean(thread));
  const actor = $derived(outbox.actor);
  const key = $derived(decision?.key() ?? composeKey(actor, context));
  let listed = $state(false);
  $effect(() => { if (keyboardOpen) listed = false; });
  const upload = $derived(uploads.get(key)), uploading = $derived(!!upload?.total);
  const lost = $derived(uploading ? 'An image was still uploading when this page closed. Attach it again.' : (upload?.kept && upload.problem) || undefined);
  const previewed = (id: string) => outbox.outgoing.some(item => item.id === id);
  const mine = $derived(outbox.items.filter(item => contextOf(item.command) === context));
  const ready = $derived(loaded && !uploading && (!!body.trim() || !!composing || images.length > 0));
  const arriving = $derived(keeping && !previewed(keeping.id) && !outbox.items.some(item => item.id === keeping!.id) ? keeping : null);
  const sendable = $derived(ready && outbox.online && !settling && !decision?.closed);
  const total = $derived(outbox.items.length + (ready ? 1 : 0) + (arriving ? 1 : 0));
  const untouched = $derived(!!decision?.returned && total > 0);
  function take() { if (decision) decision.returned = false; }
  const elsewhere = $derived(outbox.items.length - mine.length);
  const hint = $props.id();
  const writeHint = 'Write · Ctrl / ⌘ + Enter';
  const sendHint = $derived(`Send ${total} · Ctrl / ⌘ + Shift + Enter${elsewhere ? ` · ${elsewhere} on other post-its` : ''}`);
  // What this editor restored and the record it last read or wrote, kept until the editor is edited.
  let restored: { key: string; body: string; images: ImageRef[]; keeping: Held | null; original: string | null; lost?: string; failed: string } | undefined;
  let resumed: Held | null = null;
  let detach = () => {}, visit = 0;
  function open(key: string) {
    detach(); loaded = false; visit += 1;
    body = ''; images = []; keeping = previousKeep = null; unkept = failed = draftProblem = '';
    let original: string | null = null;
    try {
      const raw = record(key, actor);
      const draft = read(key, actor, raw), held = draft.keeping;
      if (draft.lost && !uploads.has(key)) uploads.set(key, { index: 0, total: 0, problem: draft.lost, kept: true });
      const writing = held && outbox.writes.get(held.id);
      const left = writing ? draft : wordsOf(draft, recorded(outbox));
      body = left.body;
      images = left.images;
      failed = draft.failed ?? '';
      if (held) original = raw;
      if (held && writing) {
        keeping = held;
        resumed = held;
        turn = finish(held, writing);
      }
    } catch { draftProblem = 'The saved draft is unreadable. Its original storage has been retained.'; }
    // Opening an editor must not write a stale read over another tab's newer draft.
    restored = { key, body, images, keeping, original, lost, failed };
    cursorStart = cursorEnd = body.length;
    detach = receive(key, { count: () => images.length, add: image => { images = [...images, image]; }, spend });
    loaded = true;
  }
  export async function stow() { finishInput(); await tick(); flushDraft(); }
  export function words() { finishInput(); return { body, images }; }
  export function spend(sent: { body: string; images: ImageRef[] }, done = false) {
    if (body === sent.body) { body = ''; cursorStart = cursorEnd = 0; if (done && keyboardOpen) toggleKeyboard(); }
    if (!uploading) uploads.delete(key);
    failed = '';
    images = images.filter(image => !sent.images.some(one => one.id === image.id));
  }
  export function focus() {
    const form = editor.form!, at = document.activeElement;
    if (at !== document.body && !form.contains(at)) return;
    editor.setSelectionRange(cursorStart, cursorEnd);
    (keyboardOpen || !matchMedia('(pointer: coarse)').matches ? editor : form.querySelector<HTMLElement>('.aim'))?.focus({ preventScroll: true });
  }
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
    const storage = key, owner = actor;
    if (failed && !shown && !images.length) untrack(() => failed = '');
    const draft = { body: shown, images, keeping: keeping ?? undefined, lost, failed: failed || undefined };
    const empty = !draft.body && !draft.images.length && !draft.keeping && !lost;
    const initial = restored;
    const unchanged = initial?.key === storage && initial.body === draft.body && initial.images === images && initial.keeping === keeping && initial.lost === lost && initial.failed === failed;
    if (!unchanged) restored = undefined;
    if (unchanged && initial.original === null) { previousKeep = keeping; return; }
    pendingSave = () => {
      // Only normalize or remove a recovered write while its original record remains.
      if (unchanged) {
        try { if (record(storage, owner) !== initial.original) return; }
        catch { return; }
      }
      const stored = store(storage, owner, draft);
      if (unchanged) initial.original = stored;
    };
    if (!conversationDraft || empty || keeping !== previousKeep) flushDraft();
    else saveTimer ??= setTimeout(flushDraft, 180);
    previousKeep = keeping;
  });
  // An open edit is saved before anything is sent, so sending never drops it; one that cannot be saved stops the send and says so here.
  $effect(() => { if (editing) return outbox.hold(async () => { const saved = await revise(); if (!saved) unkept = `Nothing was sent: this edit could not be saved. ${outbox.reason || 'Save or cancel it, then send again.'}`; return saved; }); });
  const attach = (files: File[]) => { take(); return arrive(key, actor, files, put); };
  // The text leaves the input at once and shows as being written until the workspace answers. Answers false only when it could not be kept; it then returns to the input, before anything typed since. A second press waits for the first.
  let turn: Promise<unknown> = Promise.resolve();
  function write(posting = false) {
    finishInput();
    const epoch = outbox.connection, from = visit, at = key, owner = actor;
    const next = turn.then(() => {
      if (epoch !== outbox.connection) return false;
      if (loaded && from === visit) return keep(posting);
      const why = `This was not ${posting ? 'sent' : 'written'}: the input turned or closed while an earlier message was being saved.`;
      if (loaded && at === key) failed = why;
      giveBack(at, owner, why);
      return false;
    });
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
    const held = { id: crypto.randomUUID(), body, images }, at = key, owner = actor, files = { ...attachments(images), ...(replying ? { report: replying } : {}) };
    keeping = held; cursorStart = cursorEnd = 0; body = ''; images = []; unkept = failed = ''; uploads.delete(key);
    const writing = outbox.write(thread ? { operation: 'comment', thread, body: held.body, ...files } : { operation: 'discuss', target, body: held.body, session: null, ...files }, held.id, posting);
    outbox.writes.set(held.id, writing);
    try {
      const kept = await finish(held, writing);
      if (!kept) giveBack(at, owner, refused(), held);
      return kept;
    }
    finally { outbox.writes.delete(held.id); }
  }
  const refused = () => `The written message was not kept; it is still in its input. ${outbox.reason}`;
  async function finish(held: Held, writing: Promise<boolean>) {
    const from = visit, kept = await writing;
    if (!loaded || visit !== from) return kept;
    keeping = null; decision?.saved();
    if (kept) removed = null;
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
      failed = refused();
    }
    // Settling a Write resumed by an unedited editor is still restoration, so it keeps the same check.
    if (resumed === held) { if (restored) Object.assign(restored, { body: shown, images, keeping, failed }); resumed = null; }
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
    if (action === 'send' && settling && !around?.edited) return;
    if (action === 'send') void outbox.sendAll(save === write ? prepareSend : save);
    else void save();
  }
  function paste(e: ClipboardEvent) { const files = [...(e.clipboardData?.files ?? [])].filter(f => f.type.startsWith('image/')); if (files.length) { e.preventDefault(); void attach(files); } else if (!(e.clipboardData?.getData('text') ?? '')) clipboardEmpty(); }
  let opened = '';
  $effect.pre(() => { const next = key; if (next !== opened) untrack(() => { opened = next; open(next); }); });
</script>
<svelte:window onpagehide={flushDraft} />
<svelte:document onvisibilitychange={() => { if (document.hidden) flushDraft(); }} />
{#snippet thumb(id: string)}{#await loadImage(id)}<span class="muted">…</span>{:then url}<a href={url} target="_blank" rel="noreferrer" aria-label="Enlarge attached image"><img src={url} alt="Attached" /></a>{:catch}<Notice id="image-unavailable-inline" tag="span" class="muted">Image unavailable</Notice>{/await}{/snippet}
{#snippet pendingImages()}
  {#if images.length}<div class="thumbs">{#each images as image, index}<span class="thumb">{@render thumb(image.id)}<button type="button" class="unattach" aria-label="Remove attached image" onclick={() => images = images.filter((_, i) => i !== index)}><span>×</span></button></span>{/each}</div>{/if}
{/snippet}
<ComposerFrame label={answering ? 'Decision answer' : replying ? 'Report reply' : label} decision={!!answering} thread={!!thread} open={keyboardOpen} submit={() => { if (answering) void decision!.answer(); else void outbox.sendAll(prepareSend); }}>
{#snippet offered(id: string, name: string)}
  {@const waits = decision!.waits(id)}
  <Notice id="decision-offered" tag="div" class="target offered"><button type="button" class="aim" aria-disabled={settling || undefined} aria-label={name + waits} aria-describedby={`${hint}-offered-${id}`} onclick={() => { if (!settling) { listed = false; void decision!.aim(id); } }}><strong>{name}{waits}</strong> <span id={`${hint}-offered-${id}`}>{decision!.about(id)}</span></button></Notice>
{/snippet}
{#snippet top()}
  {#if mine.length || removed || arriving}<div class="kept-list" class:editing={!!editing}>
    {#each mine as item (item.id)}
      {@const locked = outbox.locked === item.id}
      <div class="written" role="group" aria-label="Written message">
        <p class="state">{locked ? 'Sending' : written}{item.command.report ? ' · Reply on a report' : ''}</p>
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
  {#if decision}
    {@const { question, replacement, closed } = decision}
    {#if closed}<Notice id="decision-closed" tag="div" class="closed-target"><p>{question?.state === 'superseded' ? 'A new question replaced this decision.' : question?.state === 'answered' ? 'This decision is answered.' : 'This decision is closed.'}{ready ? ' Your words are kept and nothing is sent.' : ''}</p>
      {#if ready || uploading}<button type="button" disabled={!ready || !outbox.online || settling} onclick={() => void decision!.comment()}>Send as a message</button>{/if}{#if replacement}<button type="button" disabled={settling || uploading} onclick={() => void decision!.aim(replacement.id, true)}>Answer the new question</button>{/if}</Notice>{/if}
    {#if decision.id}<div class="target" class:tight={keyboardOpen}><p id={hint + '-target'}><strong>{over ? `${over}:` : replying ? 'Replying on the report:' : 'Answering'}</strong> {decision.about()}</p>{#if !keyboardOpen}<button type="button" class="aim" aria-disabled={settling || undefined} onclick={() => { if (!settling) void decision!.aim(); }}>{decision.waits() ? `Message${decision.waits()}` : 'Write a message'}</button>{/if}</div>
    {/if}
    {#if !decision.id || !keyboardOpen}
      {@const offers = decision.offered}
      {@const saved = offers.filter(offer => offer.saved)}
      {#if offers.length}<div class="offers">
      {#each offers.filter(offer => !offer.saved) as { id, label: name } (id)}{@render offered(id, name)}{/each}
      {#if saved.length === 1}{@render offered(saved[0]!.id, saved[0]!.label)}
      {:else if saved.length}
        {@const name = `${saved.length} unsent ${saved.every(offer => offer.label === 'Reply on a report') ? 'replies' : 'drafts'}`}
        {@const waits = saved.some(offer => decision!.waits(offer.id) === ' · needs a look') ? ' · needs a look' : ''}
        <Notice id="decision-offered" tag="div" class="target offered"><button type="button" class="aim" aria-expanded={listed} onclick={() => { listed = keyboardOpen || !listed; if (keyboardOpen) toggleKeyboard(); }}><strong>{name}{waits}</strong> <span aria-hidden="true">{listed ? '▾' : '▸'}</span></button></Notice>
      {/if}
      </div>{/if}
      {#if saved.length > 1}
        {#if listed}<div class="saved-list">{#each saved as { id, label: name } (id)}{@render offered(id, name)}{/each}</div>{/if}
      {/if}
    {/if}
    {#if untouched}<Notice id="draft-returned" class="muted">Messages still waiting were not sent. Tap the input before you send them.</Notice>{/if}
  {/if}
{/snippet}
{#snippet field()}
  <textarea class="text" aria-label={answering ? 'Your answer' : replying ? 'Your reply on the report' : label} aria-describedby={decision?.id ? hint + '-target' : undefined} bind:this={editor!} value={shown} use:grow={shown} inputmode={keyboardOpen ? "none" : "text"}
    onbeforeinput={finishInput} oninput={e => { take(); if (around) around.edited = true; if (e.isTrusted) edit(e.timeStamp); body = e.currentTarget.value; rememberCursor(); }}
    onpointerdown={e => {
      take(); finishInput();
      touch = e.pointerType === 'touch';
      if (touch) editor.inputMode = 'none';
    }}
    onselect={rememberCursor} onclick={() => {
      take(); rememberCursor();
      if (touch && !keyboardOpen) toggleKeyboard();
    }} onkeyup={rememberCursor} rows="1" placeholder={over ? 'Write a message to continue.' : answering ? 'Your opinion (optional)' : replying ? 'Reply on this report…' : placeholder} maxlength="65536" onpaste={paste}
    onkeydown={e => { take(); finishInput(); keyed(e, write); }}></textarea>
{/snippet}
{#snippet between()}
  {#if uploading}<Notice id="composer-uploading" class="composer-uploading">Uploading image {upload?.index} of {upload?.total}…</Notice>{/if}
  {#if !grouped || keyboardOpen}{@render pendingImages()}{/if}
{/snippet}
{#snippet row()}
    <input bind:this={input!} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label={answering ? 'Attach images to the answer' : 'Attach images'} onchange={() => { void attach([...input.files ?? []]); input.value = ''; }} />
    <button class="attach" type="button" aria-label={answering ? 'Attach an image to the answer' : 'Attach an image'} title={uploading ? 'Uploading image…' : 'Attach an image'} disabled={!outbox.online || uploading} onclick={() => input.click()}><span aria-hidden="true">{#if uploading}…{:else}{#if !grouped}+{:else}<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14M5 12h14"/></svg>{/if}{/if}</span></button>
    {#if keyboardOpen}<HideKeyboard onclick={toggleKeyboard} />{/if}
    {#if answering}
    <button type="button" class="labeled" disabled={!sendable} onclick={() => void decision!.comment(true)}>Note only</button>
    <button type="button" class="labeled" disabled={!sendable} onclick={() => void decision!.comment()}>Comment</button>
    <button type="submit" class="send labeled" aria-label="Send answer ↗" aria-describedby={hint + '-target'} disabled={!sendable}>Answer ↗</button>
    {:else}
    <button class="write action" type="button" aria-label="Write" aria-describedby={hint + "-write"} disabled={!ready}
      onpointerdown={press} onpointerup={release} onpointercancel={release} onclick={e => activate(e, () => { take(); void write(); })}>
      <span aria-hidden="true">{#if !grouped}✎{:else}<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 5l5 5M4 20l4-1L20 7a2 2 0 0 0-4-4L4 15z"/></svg>{/if}</span><span id={hint + "-write"} class="tip" role="tooltip">{writeHint}</span>
    </button>
    <button class="send action" type="submit" aria-label={replying ? 'Send reply' : 'Send'} aria-describedby={hint + "-send"} disabled={!outbox.online || outbox.sending || settling || untouched || uploading || !loaded || !total}
      onpointerdown={press} onpointerup={release} onpointercancel={release} onclick={e => activate(e)}>
      <span aria-hidden="true">{#if !grouped}➤{:else}<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20V4m-7 7 7-7 7 7"/></svg>{/if}{#if total > 1}<sup>{total}</sup>{/if}</span><span id={hint + "-send"} class="tip" role="tooltip">{sendHint}</span>
    </button>
    {/if}
{/snippet}
{#snippet after()}
  {#if grouped && !keyboardOpen}{@render pendingImages()}{/if}
  {#if unkept || failed}<Notice id="composer-unkept" class="problem">{unkept || failed}</Notice>{/if}
  {#if draftProblem}<Notice id="composer-draft-unreadable" class="problem" onclear={() => draftProblem = ''}>{draftProblem}</Notice>{/if}
  {#if upload?.problem}<Notice id="composer-upload" class="problem dismissible"><span>{upload.problem}</span> <button type="button" onclick={() => uploads.delete(key)}>Dismiss</button></Notice>{/if}
  {#if decision?.problem}<Notice id="question-problem" class="problem">{decision.problem}</Notice>{/if}
  {#if clipboardProblem}<Notice id="composer-clipboard" class="problem" revision={clipboardRevision} onclear={() => clipboardProblem = ''}>{clipboardProblem}</Notice>{/if}
  {#if keyboardOpen && dock.host === 'local'}{@render keys()}{/if}
{/snippet}
</ComposerFrame>
{#snippet keys()}
    <div {@attach keyboardSurface}><VirtualKeyboard bind:this={keyboard} disabled={false} {control} oncontrol={() => control = !control} oncopy={() => { void navigator.clipboard.writeText(body.slice(cursorStart, cursorEnd)).catch(clipboardError); }} onpaste={() => { void navigator.clipboard.readText().then(text => { if (text) insert(text); else clipboardEmpty(); }).catch(clipboardError); }} onhide={toggleKeyboard} ontext={insert} onkey={keyboardKey} oncompose={compose} onpreview={thread ? preview : undefined} /></div>
{/snippet}
<style>
  /* What is written scrolls above the input, so a long written message never pushes the input out of view. */
  .kept-list { display: grid; gap: var(--g2); max-height: min(190px, calc(var(--app-height, 100dvh) * .22)); overflow-y: auto; overscroll-behavior: contain; }
  .kept-list.editing { max-height: min(520px, calc(var(--app-height, 100dvh) * .7)); }
  @media (max-width: 899px) {
    :global(.thread-composer):has(.kept-list :global(.keyboard-open)) .kept-list { position: static; max-height: min(240px, calc(var(--app-height, 100dvh) * .32)); }
    :global(.thread-composer):has(.kept-list :global(.keyboard-open)) > :global(:is(.text, .row, .thumbs, .target, .offers)) { display: none; }
    :global(.thread-composer.keyboard-open) > :global(.thumbs) { min-height: calc(var(--width-thumb) + var(--space-thumb)); }
    :global(.thread-composer) .kept-list.editing, :global(.thread-composer.keyboard-open) .kept-list { position: static; min-height: var(--tap); max-height: min(190px, calc(var(--app-height, 100dvh) * .22)); }
  }
  @media (max-height: 500px) and (max-width: 899px) {
    :global(.thread-composer.keyboard-open) .kept-list:not(.editing):not(:has(:global(.keyboard-open))), :global(.thread-composer.keyboard-open) > :global(:is(.offers, .saved-list, .closed-target)) { display: none; }
  }
  :global(.thread-composer) .kept-list { background: var(--bg); position: absolute; bottom: 100%; left: 0; right: 0; z-index: 2; }
  .written { border: 1px dashed var(--fg); border-radius: var(--r-l); background: var(--bg); padding: var(--g2) var(--g3); }.state { margin: 0; font-size: var(--fs-meta); font-weight: 600; color: var(--fg); text-decoration: underline; }.written .prose { margin: var(--g0) 0; font-size: var(--fs-body); }.arriving .prose { color: var(--dim); }
  .acts { display: flex; gap: var(--g2); }.acts button, :global(.undo) button { font-size: var(--fs-ui); padding: var(--space-hairline) var(--g3); }.written :global(textarea) { min-height: 60px; font-size: var(--fs-read); margin: var(--g1) 0; }:global(.undo) { padding: 0 var(--g5); margin: 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  @media (max-width: 650px), (pointer: coarse) { .written :global(textarea) { font-size: var(--fs-input); } .acts button, :global(.undo) button { min-height: var(--tap); min-width: var(--tap); }.acts { gap: var(--g4); } }
  .target { display: flex; align-items: center; gap: var(--g3); min-width: 0; border-left: 3px solid var(--need); padding-left: var(--g3); font-size: var(--fs-ui); }
  .target p, :global(.offered) .aim span { flex: 1; min-width: 0; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  :global(.dismissible) button { min-height: var(--tap); min-width: var(--tap); }
  .target.tight { height: var(--g8); margin-bottom: calc(-1 * var(--g1)); }
  :global(.composer) .aim[aria-disabled] { opacity: var(--off); }
  .target button { flex: none; min-height: var(--tap); padding: 0 var(--g3); }
  .offers { display: flex; gap: var(--g2); min-width: 0; }
  .offers > :global(*) { flex: 1; min-width: 0; }
  .offers > :global(:not(:only-child) .aim span:not([aria-hidden])) { display: none; }
  .offers :global(.aim strong) { line-height: 1.2; }
  .saved-list { display: grid; grid-auto-rows: max-content; gap: var(--g2); min-height: var(--tap); max-height: min(calc(var(--tap) * 3), calc(var(--app-height, 100dvh) * .2)); overflow-y: auto; overscroll-behavior: contain; }
  :global(.offered) .aim { width: 100%; display: flex; gap: var(--g2); align-items: center; min-height: var(--tap); text-align: left; border: 1px solid var(--need); background: var(--need-bg); font-size: var(--fs-ui); }
  :global(.closed-target) { display: flex; flex-wrap: wrap; gap: var(--g2) var(--g3); font-size: var(--fs-ui); }
  :global(.closed-target) p { flex: 1 0 100%; margin: 0; font-weight: 700; }
  :global(.closed-target) button { min-height: var(--tap); }
</style>
