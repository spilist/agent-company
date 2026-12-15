/** A pane chosen in this page: the host Overlord names, its pane id (`%N`) and what the list called it. */
export interface TerminalTarget { host: string; pane: string; label: string }
/**
 * The pane open inside this page, shared by the parts that open one. The page sets `prepare` (what it closes
 * before a pane covers it) and `list` (how it shows the Terminals list).
 */
class Terminals {
  current = $state<TerminalTarget | null>(null);
  #opened = '';
  prepare = () => {};
  list = () => {};
  open(next: TerminalTarget) {
    this.prepare();
    // One history entry per opening: a second pane, or one opened where a left pane's entry is still on top, takes that entry, so one back still returns.
    if (history.state?.terminal !== this.#opened) { this.#opened = crypto.randomUUID(); history.pushState({ ...history.state, terminal: this.#opened }, ''); }
    this.current = next;
  }
  close() { if (this.current && history.state?.terminal === this.#opened) history.back(); else this.current = null; }
  /** The page moves elsewhere while a pane is open: the pane closes and the move takes its history entry (see `left`). */
  leave() { this.current = null; }
  /** Whether the top history entry belongs to a pane that was left, so the page's next address replaces it instead of stacking a step that shows nothing. */
  left() { return !this.current && !!this.#opened && history.state?.terminal === this.#opened; }
  /** After a step in history: whether it was the terminal's, closing it when its entry was left, so the page keeps its place. */
  popped() { if (!this.current) return false; if (history.state?.terminal !== this.#opened) this.current = null; return true; }
}
export const terminals = new Terminals();

const paneNumber = (pane: string) => encodeURIComponent(pane.replace(/^%/, ''));
/** Overlord's terminal screen made for this board's frame; Overlord admits only the configured board to frame it. */
export const embedAddress = (page: string, t: TerminalTarget) => `${page}/embed/t/${encodeURIComponent(t.host)}/${paneNumber(t.pane)}`;
/** Overlord's own page for the pane, in the same tab, with the way back: the fallback when the frame cannot open. */
export const overlordAddress = (page: string, t: { host: string; pane: string }, from: string) => `${page}/t/${encodeURIComponent(t.host)}/${paneNumber(t.pane)}?from=${encodeURIComponent(from)}`;

/** What the framed Overlord said, already checked against the pane this page asked for. */
export type FrameSignal =
  | { state: 'booted' }
  | { state: 'ready'; label: string }
  | { state: 'missing' }
  | { state: 'unreachable'; reason: string }
  | { state: 'back' };

const text = (value: unknown) => (typeof value === 'string' ? value : '');

/**
 * Reads a message only from the frame this page made, at Overlord's origin; anything else is ignored.
 * A pane that is not the one asked for is reported as missing, so the bar never names a pane the frame does not show.
 */
export function frameSignal(event: MessageEvent, page: string, frame: Window | null | undefined, target: TerminalTarget): FrameSignal | null {
  if (!frame || event.source !== frame || event.origin !== page) return null;
  const data: unknown = event.data;
  if (!data || typeof data !== 'object' || (data as Record<string, unknown>).overlord !== 'terminal') return null;
  const m = data as Record<string, unknown>;
  if (m.state === 'booted' || m.state === 'back') return { state: m.state };
  const same = m.host === target.host && m.pane === target.pane;
  if (m.state === 'ready') return same ? { state: 'ready', label: [text(m.target), text(m.agent)].filter(Boolean).join(' · ') } : { state: 'missing' };
  if (m.state === 'missing') return { state: 'missing' };
  if (m.state === 'unreachable') return same ? { state: 'unreachable', reason: text(m.reason) } : { state: 'missing' };
  return null;
}
