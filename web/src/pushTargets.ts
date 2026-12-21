export type PushTargetType = 'ac-push-match' | 'ac-push-open' | 'ac-push-prepare';
export function pushTargetMessage(event: MessageEvent): { type: PushTargetType; target: URL } | null {
  const type = event.data?.type;
  if ((type !== 'ac-push-match' && type !== 'ac-push-open' && type !== 'ac-push-prepare') || typeof event.data.url !== 'string') return null;
  try { return { type, target: new URL(event.data.url, location.origin) }; } catch { return null; }
}
function pathKey(value: string, root: string) {
  try { return JSON.stringify((value === root.slice(0, -1) ? root : value).split('/').map(decodeURIComponent)); } catch { return null; }
}
export function pushTargetMatches(target: URL, root: string, origin: string, pathname: string, address: string) {
  const targetPath = pathKey(target.pathname, root);
  return target.origin === origin && targetPath !== null && targetPath === pathKey(pathname, root) && targetPath === pathKey(address, root);
}
