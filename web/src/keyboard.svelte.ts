import { getContext, type Snippet } from 'svelte';

type Owner = {
  editor: HTMLTextAreaElement;
  flush: () => void;
  keys: Snippet;
  composer?: boolean;
};

// The editor owns composition. Its keys have one host, independent of scroll position.
export class KeyboardDock {
  constructor(private readonly wide?: () => boolean) {}
  current = $state.raw<Owner>();
  boardHeight = $state(0);
  get pane() { return this.current?.editor.closest('.pane'); }

  get host() {
    if (!this.wide) return 'local';
    if (!this.wide()) return 'shell';
    if (this.current?.composer) return 'local';
    return this.pane ? 'pane' : 'shell';
  }

  // A fixed composer sits outside stage flow. Reserve its actual height so
  // even the last post-it can scroll fully above the keys.
  measureBoard() {
    const form = this.current?.editor.form;
    if (!form || this.pane || !this.current?.composer) return;
    const observer = new ResizeObserver(() => {
      this.boardHeight = getComputedStyle(form).position === 'fixed' ? form.offsetHeight : 0;
    });
    observer.observe(form);
    return () => { observer.disconnect(); this.boardHeight = 0; };
  }

  show(owner: Owner) {
    this.current?.flush();
    this.current = owner;
    owner.editor.inputMode = 'none';
    owner.editor.focus({ preventScroll: true });
  }

  release(flush: Owner['flush']) {
    if (this.current?.flush === flush) this.current = undefined;
  }
}

// The design catalogue renders components in isolation.
export const keyboardDock = () => getContext<KeyboardDock>(KeyboardDock) ?? new KeyboardDock();

export function keyboardSurface(node: HTMLElement) {
  const suppress = (event: Event) => event.preventDefault();
  node.addEventListener('touchstart', suppress, { passive: false });
  node.addEventListener('contextmenu', suppress);
  return () => {
    node.removeEventListener('touchstart', suppress);
    node.removeEventListener('contextmenu', suppress);
  };
}

const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
export function boundary(text: string, at: number, direction: -1 | 1) {
  const part = graphemes.segment(text).containing(direction < 0 ? at - 1 : at);
  if (!part) return direction < 0 ? 0 : text.length;
  return direction < 0 ? part.index : part.index + part.segment.length;
}
export function moveCaret(editor: HTMLTextAreaElement, text: string, start: number, end: number, key: string): [number, number] {
  const shifted = key.startsWith('S-');
  const direction = shifted ? key.slice(2) : key;
  if (!['Left', 'Right', 'Up', 'Down'].includes(direction)) return [start, end];
  const at = editor.selectionDirection === 'backward' ? start : end;
  let next = at;
  if (direction === 'Left') next = boundary(text, at, -1);
  if (direction === 'Right') next = boundary(text, at, 1);
  if (direction === 'Up' || direction === 'Down') {
    const line = text.lastIndexOf('\n', at - 1) + 1;
    const column = at - line;
    if (direction === 'Up' && line > 0) { const previous = text.lastIndexOf('\n', line - 2) + 1; next = Math.min(line - 1, previous + column); }
    if (direction === 'Down') { const after = text.indexOf('\n', at); if (after >= 0) { const finish = text.indexOf('\n', after + 1); next = Math.min(finish < 0 ? text.length : finish, after + 1 + column); } }
  }
  const anchor = editor.selectionDirection === 'backward' ? end : start;
  start = shifted ? Math.min(anchor, next) : next;
  end = shifted ? Math.max(anchor, next) : next;
  editor.setSelectionRange(start, end, shifted && next < anchor ? 'backward' : 'forward');
  return [start, end];
}
