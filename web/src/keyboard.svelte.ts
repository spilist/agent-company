import { getContext, type Snippet } from 'svelte';

type Owner = {
  editor: HTMLTextAreaElement;
  flush: () => void;
  keys?: Snippet;
};

// One owner per workspace. The ordinary composers already sit at the bottom.
// A field in scrolling content supplies its keys to the surrounding flex column.
export class KeyboardDock {
  constructor(readonly local = false) {}
  current = $state.raw<Owner>();
  boardHeight = $state(0);
  get pane() { return this.current?.editor.closest('.pane'); }

  // A fixed composer sits outside stage flow. Reserve its actual height so
  // even the last post-it can scroll fully above the keys.
  measureBoard() {
    const form = this.current?.editor.form;
    if (!form || this.pane || this.current?.keys) return;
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
export const keyboardDock = () => getContext<KeyboardDock>(KeyboardDock) ?? new KeyboardDock(true);

export function keyboardSurface(node: HTMLElement) {
  const suppress = (event: Event) => event.preventDefault();
  node.addEventListener('touchstart', suppress, { passive: false });
  node.addEventListener('contextmenu', suppress);
  return () => {
    node.removeEventListener('touchstart', suppress);
    node.removeEventListener('contextmenu', suppress);
  };
}
