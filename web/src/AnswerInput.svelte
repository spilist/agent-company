<script lang="ts">
  import { onDestroy, tick, type Snippet } from 'svelte';
  import { keyboardDock, keyboardSurface } from './keyboard.svelte.ts';
  import HideKeyboard from './HideKeyboard.svelte';
  import VirtualKeyboard from '../../vendor/overlord/web/src/VirtualKeyboard.svelte';
  import Notice from './Notice.svelte';
  import { noticeInput } from './noticeInput.ts';
  let { value = $bindable(''), composing = $bindable(''), draft = $bindable(''), open: opened = $bindable(false), label = 'Your answer', placeholder = 'Or explain it in your own words, or paste an image…', rows = 2, controls = true, editorClass = undefined, fieldClass = undefined, onpaste, onkeydown, children }: { value: string; composing?: string; draft?: string; open?: boolean; label?: string; placeholder?: string; rows?: number; controls?: boolean; editorClass?: string; fieldClass?: string; onpaste?: (event: ClipboardEvent) => void; onkeydown?: (event: KeyboardEvent) => void; children?: Snippet } = $props();
  const id = $props.id();
  const dock = keyboardDock();
  const open = $derived(dock.current?.flush === flush);
  $effect(() => { opened = open; });
  let touch = false;
  let editor: HTMLTextAreaElement;
  let keyboard: VirtualKeyboard | undefined = $state();
  let control = $state(false), problem = $state(''), problemRevision = $state(0);
  function clipboardError() { problem = 'Clipboard access was not available.'; problemRevision++; }
  function clipboardEmpty() { problem = 'The clipboard was empty, so nothing was pasted.'; problemRevision++; }
  let start = 0, end = 0;
  $effect(() => { draft = value.slice(0, start) + composing + value.slice(composing ? end : start); });
  // The composing syllable is shown inside the input at the caret, so it is never drawn away from where it will land.
  const shown = $derived(value.slice(0, start) + composing + value.slice(composing ? end : start));
  $effect(() => { if (composing) void tick().then(() => editor.setSelectionRange(start + composing.length, start + composing.length)); });
  $effect(() => { if (!problem) return; void tick().then(() => editor?.closest('form')?.querySelector<HTMLElement>('[data-notice="answer-clipboard"]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })); });
  function remember() { if (composing) return; start = editor.selectionStart; end = editor.selectionEnd; }
  function insert(text: string) {
    if (text.includes('\x1b')) return;
    text = text.slice(0, Math.max(0, 65536 - value.length + end - start));
    value = value.slice(0, start) + text + value.slice(end);
    start += text.length; end = start;
    void tick().then(() => editor.setSelectionRange(start, end));
    noticeInput();
  }
  function key(key: string) {
    if (key === 'C-a') { start = 0; end = value.length; editor.setSelectionRange(start, end); control = false; return; }
    if (key === 'C-c' || key === 'C-x') {
      const captured = { value, start, end };
      void navigator.clipboard.writeText(value.slice(start, end)).then(() => {
        if (key === 'C-x' && value === captured.value && start === captured.start && end === captured.end) insert('');
      }).catch(clipboardError);
      control = false; return;
    }
    if (key === 'C-v') { pasteClipboard(); control = false; return; }
    if (key.startsWith('C-')) { control = false; return; }
    const bounds = [...new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(value)].map(part => part.index).concat(value.length);
    if (key === 'BSpace') { if (start === end && start > 0) start = bounds.filter(i => i < start).at(-1) ?? 0; insert(''); }
    else if (key === 'Enter') insert('\n');
    else {
      const shifted = key.startsWith('S-'), direction = shifted ? key.slice(2) : key;
      if (!['Left', 'Right', 'Up', 'Down'].includes(direction)) return;
      const at = editor.selectionDirection === 'backward' ? start : end;
      let next = at;
      if (direction === 'Left') next = bounds.filter(i => i < at).at(-1) ?? 0;
      if (direction === 'Right') next = bounds.find(i => i > at) ?? value.length;
      if (direction === 'Up' || direction === 'Down') {
        const line = value.lastIndexOf('\n', at - 1) + 1, column = at - line;
        if (direction === 'Up' && line > 0) { const previous = value.lastIndexOf('\n', line - 2) + 1; next = Math.min(line - 1, previous + column); }
        if (direction === 'Down') { const after = value.indexOf('\n', at); if (after >= 0) { const finish = value.indexOf('\n', after + 1); next = Math.min(finish < 0 ? value.length : finish, after + 1 + column); } }
      }
      const anchor = editor.selectionDirection === 'backward' ? end : start;
      start = shifted ? Math.min(anchor, next) : next; end = shifted ? Math.max(anchor, next) : next;
      editor.setSelectionRange(start, end, shifted && next < anchor ? 'backward' : 'forward');
    }
  }
  function pasteClipboard() { void navigator.clipboard.readText().then(text => { if (text) insert(text); else clipboardEmpty(); }).catch(clipboardError); }
  async function show() {
    remember();
    dock.show({ editor, flush, keys });
    await tick();
    if (open) editor.scrollIntoView({ block: 'center', inline: 'nearest' });
  }
  export function hide() { if (open) { flush(); dock.release(flush); editor.blur(); } }
  export function flush() { keyboard?.flush(); }
  onDestroy(() => { flush(); dock.release(flush); });
</script>
<div class={fieldClass} class:keyboard-open={open}>
  <div class="field-head">
    <label for={id}>{label}</label>
    {#if open && controls}<HideKeyboard onclick={hide} />{/if}
  </div>
  <textarea {id} class={editorClass} bind:this={editor!} value={shown} oninput={e => { value = e.currentTarget.value; remember(); }} {rows} maxlength="65536" inputmode={open ? 'none' : 'text'} {placeholder} onpaste={e => { onpaste?.(e); if (!e.defaultPrevented && !(e.clipboardData?.files?.length) && !(e.clipboardData?.getData('text') ?? '')) clipboardEmpty(); }} onpointerdown={e => { flush(); touch = e.pointerType === 'touch'; if (touch) editor.inputMode = 'none'; }} onselect={remember} onclick={() => { remember(); if (touch && !open) void show(); }} onkeyup={remember} onkeydown={e => { flush(); onkeydown?.(e); }}></textarea>
</div>
{@render children?.()}
{#if problem}<Notice id="answer-clipboard" revision={problemRevision} onclear={() => problem = ''}>{problem}</Notice>{/if}
{#if open && dock.host === 'local'}{@render keys()}{/if}
{#snippet keys()}
  <div {@attach keyboardSurface}>
  <VirtualKeyboard bind:this={keyboard} disabled={false} {control} oncontrol={() => control = !control} oncopy={() => { void navigator.clipboard.writeText(value.slice(start, end)).catch(clipboardError); }} onpaste={pasteClipboard} onhide={hide} ontext={insert} onkey={key} oncompose={(text: string) => { composing = text; if (text) noticeInput(); }} />
  </div>
{/snippet}

<style>
  .field-head { display: flex; align-items: center; justify-content: space-between; gap: var(--g2); }
  textarea { display: block; }
  textarea:not(.text):focus::placeholder { color: transparent; }
  @media (max-width: 650px), (pointer: coarse) { textarea { font-size: var(--fs-input); } }</style>
