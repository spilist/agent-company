export interface TerminalRoute {
  host: string;
  pane: string;
}

export interface FileRoute {
  path: string;
  line: number;
  preview: boolean;
}

export interface DrawerRoute {
  tab: 'changes' | 'files';
  dir: string;
  diff: string;
  since?: number;
}

function encodeDrawerQuery(params: URLSearchParams, drawer: DrawerRoute): void {
  params.set('drawer', drawer.tab);
  if (drawer.tab === 'files' && drawer.dir) params.set('dir', drawer.dir);
  if (drawer.tab === 'changes' && drawer.diff) {
    params.set('diff', drawer.diff);
    if (drawer.since && drawer.since > 0) params.set('since', String(drawer.since));
  }
}

/** `file=...[&line=N][&preview=1]`: the query naming an open file, as `parseFileQuery` reads it back. */
export function fileSearch(file: { path: string; line?: number; preview?: boolean }): string {
  const params = new URLSearchParams({ file: file.path });
  if (file.line && file.line > 0) params.set('line', String(file.line));
  if (file.preview) params.set('preview', '1');
  return params.toString();
}

/** Encodes a file that belongs to no terminal into `/f/<host>?file=...`. */
export const filePagePath = (host: string, file: FileRoute): string =>
  `/f/${encodeURIComponent(host)}?${fileSearch(file)}`;

function encodeOverlayQuery(
  file?: { path: string; line?: number; preview?: boolean } | null,
  drawer?: DrawerRoute | null,
): string {
  if (file?.path) return fileSearch(file);
  const params = new URLSearchParams();
  if (drawer) encodeDrawerQuery(params, drawer);
  return params.toString();
}

/** Encodes a terminal selection (and optional open file or drawer) into `/t/<host>/<paneId>[?...]`. */
export function terminalPath(
  host: string,
  pane: string,
  file?: { path: string; line?: number; preview?: boolean } | null,
  drawer?: DrawerRoute | null,
): string {
  const id = pane.startsWith('%') ? pane.slice(1) : pane;
  const base = `/t/${encodeURIComponent(host)}/${encodeURIComponent(id)}`;
  const q = encodeOverlayQuery(file, drawer);
  return q ? `${base}?${q}` : base;
}

/** Parses `?file=...&line=...&preview=1` back into a file route. */
export function parseFileQuery(search: string): FileRoute | null {
  const params = new URLSearchParams(search);
  const path = params.get('file')?.trim() ?? '';
  if (!path) return null;
  const rawLine = Number(params.get('line') ?? '0');
  const line = Number.isInteger(rawLine) && rawLine > 0 ? rawLine : 0;
  const preview = params.get('preview') === '1';
  return { path, line, preview };
}

/** Parses `?drawer=changes|files[&dir=...][&diff=...]` back into a drawer route. */
export function parseDrawerQuery(search: string): DrawerRoute | null {
  const params = new URLSearchParams(search);
  const tab = params.get('drawer');
  if (tab !== 'changes' && tab !== 'files') return null;
  const dir = tab === 'files' ? (params.get('dir')?.trim() ?? '') : '';
  const diff = tab === 'changes' ? (params.get('diff')?.trim() ?? '') : '';
  const rawSince = tab === 'changes' && diff ? Number(params.get('since') ?? '0') : 0;
  const since = Number.isInteger(rawSince) && rawSince > 0 ? rawSince : undefined;
  return since ? { tab, dir, diff, since } : { tab, dir, diff };
}

export interface BoardLink {
  href: string;
  /** Whether `href` is the board page this page was opened from. */
  returns: boolean;
}

/** Where the board item leads: the `?from=` address when, as the browser would resolve it, it lies
 *  under the configured board address, and the board itself for any other address. */
export function boardLink(board: string, search: string): BoardLink | null {
  if (!board) return null;
  let from = '';
  try {
    from = new URL(new URLSearchParams(search).get('from') ?? '').href;
  } catch {
    from = '';
  }
  const returns = from.startsWith(board);
  return { href: returns ? from : board, returns };
}

/** Whether a direct load of a terminal puts the list under it in history: on a narrow screen,
 *  unless a board page opened it, which is then what back returns to. */
export function listUnderTerminal(wide: boolean, board: BoardLink | null, detail: boolean): boolean {
  return !wide && !board?.returns && !detail;
}

/** `/embed/t/<host>/<pane>`: one terminal shown inside a board page's frame (`OVERLORD_BOARD`). */
export const isEmbedded = (pathname: string): boolean => pathname.startsWith('/embed/t/');

/** The address of a terminal inside the embedded screen, or `null` for any other page, which it never shows. */
export function embeddedUrl(url: string): string | null {
  return url.startsWith('/t/') ? '/embed' + url : null;
}

/** Pushes or replaces browser history when the URL actually changes. Inside a board's frame it only
 *  replaces and stays on its terminal, so the board's back button is never spent inside the frame. */
export function syncHistory(url: string, state: Record<string, unknown>, replace = false): void {
  if (isEmbedded(location.pathname)) {
    const inside = embeddedUrl(url);
    if (inside === null) return;
    url = inside;
    replace = true;
  }
  if (location.pathname + location.search === url) return;
  if (replace) history.replaceState(state, '', url);
  else history.pushState(state, '', url);
}

/** Parses `/f/<host>` into the host name: the page of a file that belongs to no terminal,
 *  `/f/<host>?file=<absolute path>[&line=N][&preview=1]`, with the query of `parseFileQuery`. */
export function parseFilePage(pathname: string): string | null {
  const match = /^\/f\/([^/]+)\/?$/.exec(pathname);
  if (!match) return null;
  try {
    return decodeURIComponent(match[1]!) || null;
  } catch {
    return null;
  }
}

/** Parses `/t/<host>/<paneId>` back into a host name and tmux pane ID (e.g. `%0`). */
export function parseRoute(pathname: string): TerminalRoute | null {
  const match = /^(?:\/embed)?\/t\/([^/]+)\/([^/]+)\/?$/.exec(pathname);
  if (!match) return null;
  try {
    const host = decodeURIComponent(match[1]!);
    const raw = decodeURIComponent(match[2]!);
    if (!host || !raw) return null;
    const pane = /^\d+$/.test(raw) ? `%${raw}` : raw;
    return { host, pane };
  } catch {
    return null;
  }
}
