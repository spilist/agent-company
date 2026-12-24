import type { TerminalRoute } from './route';
import type { Session } from './protocol';

/** What the embedded terminal tells the board page that frames it. Nothing is read back. */
export type BoardMessage =
  | { state: 'booted' }
  | { state: 'ready'; host: string; pane: string; target: string; agent: string }
  | { state: 'opening'; host: string; pane: string }
  | { state: 'missing'; host: string; pane: string }
  | { state: 'unreachable'; host: string; pane: string; reason: string }
  | { state: 'back' };

/** The framed pane's host as this page reads it, or `undefined` when no peer has that name. */
export interface FramedHost {
  name: string;
  online: boolean;
  failed: boolean;
  sessions: Session[] | undefined;
  reason: string;
}

/** Which pane the frame shows, from this page's own reading; `opening` while the host has not answered yet. */
export function framedPane(route: TerminalRoute | null, host: FramedHost | undefined): BoardMessage {
  if (!route || !host) return { state: 'missing', host: route?.host ?? '', pane: route?.pane ?? '' };
  if (host.online && host.sessions) {
    const session = host.sessions.find((s) => s.pane === route.pane);
    return session
      ? { state: 'ready', host: host.name, pane: session.pane, target: session.target, agent: session.agent }
      : { state: 'missing', host: host.name, pane: route.pane };
  }
  if (host.failed) return { state: 'unreachable', host: host.name, pane: route.pane, reason: host.reason };
  return { state: 'opening', host: host.name, pane: route.pane };
}

/** Posts to the frame's parent, addressed to the configured board's origin only, so no other page can read it. */
export function tellBoard(board: string, message: BoardMessage): void {
  let origin: string;
  try {
    origin = new URL(board).origin;
  } catch {
    return;
  }
  if (window.parent === window) return;
  window.parent.postMessage({ overlord: 'terminal', ...message }, origin);
}
