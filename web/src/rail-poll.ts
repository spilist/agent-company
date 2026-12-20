export function poll<T>(root: string, token: string, path: string, parse: (raw: unknown) => T,
  read: (value: T) => void, fail: (denied: boolean) => void, refreshTime: () => void) {
  const url = root.replace(/\/$/, '') + '/api/' + path;
  const headers = { Authorization: 'Bearer ' + token };
  let timer: ReturnType<typeof setTimeout>;
  let request: AbortController | undefined;
  function stop() {
    clearTimeout(timer);
    request?.abort();
  }
  async function refresh() {
    stop();
    refreshTime();
    if (document.hidden) return;
    const controller = request = new AbortController();
    const signal = AbortSignal.any([controller.signal, AbortSignal.timeout(7000)]);
    try {
      const response = await fetch(url, { headers, signal, cache: 'no-store' });
      if (controller.signal.aborted) return;
      if (response.status === 401 || response.status === 403) {
        fail(true);
      } else {
        if (!response.ok) throw Error();
        const next = parse(await response.json());
        if (controller.signal.aborted) return;
        signal.throwIfAborted();
        read(next);
      }
    } catch {
      if (controller.signal.aborted) return;
      fail(false);
    }
    timer = setTimeout(refresh, 15000);
  }
  document.addEventListener('visibilitychange', refresh);
  void refresh();
  return () => { stop(); document.removeEventListener('visibilitychange', refresh); };
}
