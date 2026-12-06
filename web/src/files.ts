export interface FileRef { root: string; path: string; anchor?: string }
export interface FileEntry {
  reference: FileRef; name: string; kind: 'directory' | 'markdown' | 'text' | 'image' | 'pdf' | 'audio' | 'video' | 'download' | 'unsupported';
  mime: string; size: number; version: string; observed_at: number;
}
export interface FileRoots { host: string; epoch: string; roots: { id: string; label: string; path: string; kind: string }[] }
export interface FileListing { entry: FileEntry; entries: FileEntry[]; next: string | null; scanned: number; skipped: number }
export interface FileText { entry: FileEntry; source: string; html: string | null; digest: string; notice: string | null }
interface Receipt { id: string; epoch: string; state: string; expires: number | null }

export class FileError extends Error {
  constructor(public code: string, message: string) { super(message); }
}

export class FilesClient {
  private generation = 0;
  private active: Receipt | null = null;
  private serial: Promise<unknown> = Promise.resolve();
  private known = new Set<string>();
  private rootSequence = 0;
  private epoch: string | null = null;
  constructor(private endpoint: string, private token: () => string, private status: (message: string) => void) {}
  restore() {
    try { this.known = new Set(JSON.parse(sessionStorage.getItem('ac.files.pending-close') ?? '[]')); }
    catch { this.status('A saved file session could not be decoded. Its remote state is unknown.'); }
  }
  private save() { sessionStorage.setItem('ac.files.pending-close', JSON.stringify([...this.known])); }
  private async request<T>(route: string, token: string, body?: object): Promise<T> {
    if (!token) throw new FileError('authentication', 'Reconnect to read files.');
    const response = await fetch(`${this.endpoint}/files/${route}`, {
      method: body ? 'POST' : 'GET', credentials: 'same-origin',
      headers: { Authorization: `Bearer ${token}`, ...(body ? { 'Content-Type': 'application/json' } : {}) },
      ...(body ? { body: JSON.stringify(body) } : {}), signal: AbortSignal.timeout(10000),
    });
    const result = await response.json();
    if (!response.ok) throw new FileError(result.code ?? 'unavailable', result.error ?? 'File browsing is unavailable.');
    return result;
  }
  read<T>(route: string, selection?: Record<string, string>): Promise<T> {
    return this.request<T>(route + (selection ? `?${new URLSearchParams(selection)}` : ''), this.token());
  }
  async roots(): Promise<FileRoots> {
    const sequence = ++this.rootSequence; const generation = this.generation;
    const roots = await this.read<FileRoots>('roots');
    if (sequence !== this.rootSequence || generation !== this.generation) throw new FileError('superseded', 'A newer file observation superseded this response.');
    if (this.epoch !== roots.epoch) { ++this.generation; this.active = null; this.epoch = roots.epoch; }
    return roots;
  }
  private observed(receipt: Receipt): Receipt { ++this.rootSequence; this.epoch = receipt.epoch; return receipt; }
  private async closeKnown(token: string) {
    const results = await Promise.allSettled([...this.known].map(async id => {
      await this.request<Receipt>('session', token, { action: 'close', id });
      this.known.delete(id); this.save();
    }));
    this.status(results.some(r => r.status === 'rejected') || this.known.size ? 'Remote close unconfirmed. Reconnect to retry closing the known file sessions.' : '');
  }
  reconnect(): Promise<void> { return this.disconnect(); }
  disconnect(): Promise<void> {
    ++this.generation; this.active = null;
    return this.closeKnown(this.token());
  }
  session(): Promise<Receipt> {
    const generation = this.generation;
    const token = this.token();
    const run = async () => {
      const live = () => { if (generation !== this.generation || token !== this.token()) throw new FileError('closed', 'File reads stopped.'); };
      live();
      if (this.active && this.active.expires! > Date.now() + 60000) return this.active;
      if (this.active) {
        const receipt = await this.request<Receipt>('session', token, { action: 'renew', id: this.active.id });
        live(); this.active = this.observed(receipt); return receipt;
      }
      await this.closeKnown(token); live();
      if (this.known.size) throw new FileError('unconfirmed', 'Remote close unconfirmed. Reconnect to retry.');
      const reserved = await this.request<Receipt>('session', token, { action: 'reserve' });
      this.known.add(reserved.id); this.save();
      if (generation !== this.generation || token !== this.token()) { await this.closeKnown(token); live(); }
      this.observed(reserved);
      const receipt = await this.request<Receipt>('session', token, { action: 'activate', id: reserved.id });
      live(); this.active = this.observed(receipt); return receipt;
    };
    const next = this.serial.then(run, run);
    this.serial = next.catch(() => {});
    return next;
  }
  async text(entry: FileEntry): Promise<FileText> {
    const view = await this.session();
    return this.read('text', { ...entry.reference, version: entry.version, view: view.id });
  }
  async bytes(entry: FileEntry): Promise<string> {
    const view = await this.session();
    return `${this.endpoint}/files/view/${view.id}/${encodeURIComponent(entry.reference.root)}?${new URLSearchParams({ path: entry.reference.path, version: entry.version })}`;
  }
  rebind(text: FileText, bytes: string): FileText {
    if (!text.html) return text;
    const prefix = new URL(`${this.endpoint}/files/view/`, location.href);
    const id = new URL(bytes, location.href).pathname.slice(prefix.pathname.length).split('/')[0];
    const template = document.createElement('template'); template.innerHTML = text.html;
    for (const image of template.content.querySelectorAll('img[src]')) {
      const url = new URL(image.getAttribute('src')!, location.href);
      if (url.origin !== prefix.origin || !url.pathname.startsWith(prefix.pathname)) continue;
      const path = url.pathname.slice(prefix.pathname.length); const separator = path.indexOf('/');
      if (separator > 0) image.setAttribute('src', `${prefix.pathname}${id}${path.slice(separator)}${url.search}${url.hash}`);
    }
    return { ...text, html: template.innerHTML };
  }
}

export function fileSelection(url: URL): FileRef | null {
  return url.searchParams.has('file_root') ? { root: url.searchParams.get('file_root')!, path: url.searchParams.get('file_path') ?? '', anchor: url.searchParams.get('file_anchor') ?? '' } : null;
}
