self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', event => event.waitUntil(self.clients.claim()));
self.addEventListener('push', event => {
  let data = {};
  try { data = event.data?.json() ?? {}; } catch { /* Use the generic notification. */ }
  const url = safeUrl(data.url);
  event.waitUntil(self.registration.showNotification(typeof data.title === 'string' ? data.title : 'Agent Company', {
    body: typeof data.body === 'string' ? data.body : 'There is an update.',
    tag: typeof data.tag === 'string' ? data.tag : 'agent-company',
    data: { url },
  }));
});
function safeUrl(value) {
  try {
    const url = new URL(typeof value === 'string' ? value : '/agent-company/', self.location.origin);
    if (url.origin === self.location.origin && (url.pathname === '/agent-company' || url.pathname.startsWith('/agent-company/'))) return url.href;
  } catch { /* Fall back to the workspace. */ }
  return new URL('/agent-company/', self.location.origin).href;
}
function workspacePath(url) {
  try {
    const candidate = new URL(url);
    if (candidate.origin !== self.location.origin) return '';
    if (candidate.pathname === '/agent-company' || candidate.pathname === '/agent-company/') return '/agent-company/';
    return candidate.pathname.startsWith('/agent-company/') ? candidate.pathname : '';
  } catch { return ''; }
}
function workspaceClient(url) { return !!workspacePath(url); }
function samePage(url, target) {
  const path = workspacePath(url);
  if (!path || path !== workspacePath(target)) return false;
  const query = new URL(url).searchParams;
  return !query.has('wiki') && !query.has('read');
}
self.addEventListener('notificationclick', event => {
  event.notification.close();
  const target = safeUrl(event.notification.data?.url);
  event.waitUntil(self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then(async clients => {
    const existing = clients.find(client => client.url === target) ?? clients.find(client => samePage(client.url, target));
    if (existing) {
      existing.postMessage({ type: 'ac-push-open', url: target });
      return existing.focus();
    }
    const other = clients.find(client => workspaceClient(client.url) && typeof client.navigate === 'function');
    if (other) {
      try {
        const navigated = await other.navigate(target);
        if (navigated?.focus) return navigated.focus();
      } catch {}
    }
    return self.clients.openWindow(target);
  }));
});
