export interface ImageRef { id: string; mime: string; size: number; client_release?: string }
/** One authenticated read per id, kept until it fails so that a later call reads again. */
export function cachedRead(url: (id: string) => string, token: () => string, failure: string, read: (response: Response) => Promise<string>) {
  const cache = new Map<string, Promise<string>>();
  return (id: string): Promise<string> => {
    if (!cache.has(id)) cache.set(id, (async () => {
      const response = await fetch(url(id), { headers: { Authorization: `Bearer ${token()}` }, signal: AbortSignal.timeout(10000) });
      if (!response.ok) throw new Error(failure);
      return await read(response);
    })().catch(e => { cache.delete(id); throw e; }));
    return cache.get(id)!;
  };
}
export const narrow = () => !matchMedia('(min-width: 900px)').matches;
export function safeLink(value: string): string | undefined {
  try { const url = new URL(value); return ['https:', 'http:'].includes(url.protocol) ? url.href : undefined; }
  catch { return undefined; }
}
export const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
export const clock = (at: string) => new Date(at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
/** A time of day, or the date once it is older; it never counts up, so what is drawn does not change as the clock moves. */
export const stamp = (at: string) => { const d = new Date(at); return d.toDateString() === new Date().toDateString() ? d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : d.toLocaleDateString([], { month: 'short', day: 'numeric' }); };
/** How long ago a recorded time was, in whole minutes, hours and days, never negative. */
export function elapsed(since: string | number, now: number): string {
  const at = typeof since === 'number' ? since : Date.parse(since);
  const minutes = Math.max(0, Math.floor((now - at) / 60000));
  const [days, hours] = [Math.floor(minutes / 1440), Math.floor(minutes / 60) % 24];
  return days ? `${days}d ${hours}h` : hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
}
