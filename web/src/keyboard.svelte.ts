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
