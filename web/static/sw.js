self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', event => event.waitUntil(self.clients.claim()));
function workspaceClient(client) {
  const url = new URL(client.url);
  return url.origin === self.location.origin && (url.pathname === '/agent-company' || url.pathname.startsWith('/agent-company/'));
}
let cancelPrepare = null;
function prepareOpenPages(url, click) {
  return new Promise(resolve => {
    const finish = () => { cancelPrepare = null; resolve(); };
    const timer = setTimeout(async () => {
      cancelPrepare = null;
      if (latestClick !== click) return finish();
      const clients = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      if (latestClick !== click) return finish();
      await Promise.all(clients.filter(workspaceClient).map(client => ask(client, 'ac-push-prepare', url)));
      finish();
    }, 75);
    cancelPrepare = () => { clearTimeout(timer); finish(); };
  });
}
self.addEventListener('push', event => {
  let data = {};
  try { data = event.data?.json() ?? {}; } catch { /* Use the generic notification. */ }
  const url = safeUrl(data.url);
  const shown = self.registration.showNotification(typeof data.title === 'string' ? data.title : 'Agent Company', {
    body: typeof data.body === 'string' ? data.body : 'There is an update.',
    tag: typeof data.tag === 'string' ? data.tag : 'agent-company',
    data: { url },
  });
  event.waitUntil(Promise.all([shown, prepareOpenPages(url, latestClick)]));
});
function safeUrl(value) {
  try {
    const url = new URL(typeof value === 'string' ? value : '/agent-company/', self.location.origin);
    if (url.origin === self.location.origin && (url.pathname === '/agent-company' || url.pathname.startsWith('/agent-company/'))) return url.href;
  } catch { /* Fall back to the workspace. */ }
  return new URL('/agent-company/', self.location.origin).href;
}
// Client.url can still name the document loaded before a history.pushState.
// Ask the pages which one shows this conversation, then recheck at delivery.
function ask(client, type, url) {
  return new Promise(resolve => {
    const { port1, port2 } = new MessageChannel();
    const done = ok => { clearTimeout(timer); port1.close(); resolve(ok); };
    const timer = setTimeout(() => done(false), 250);
    port1.onmessage = event => done(event.data === true);
    try { client.postMessage({ type, url }, [port2]); }
    catch { done(false); }
  });
}
let latestClick = 0;
self.addEventListener('notificationclick', event => {
  cancelPrepare?.();
  const click = ++latestClick;
  event.notification.close();
  const target = safeUrl(event.notification.data?.url);
  event.waitUntil(self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then(async clients => {
    const pages = clients.filter(workspaceClient);
    const matches = await Promise.all(pages.map(client => ask(client, 'ac-push-match', target)));
    if (click !== latestClick) return;
    for (const [index, page] of pages.entries()) {
      if (!matches[index]) continue;
      const opened = await ask(page, 'ac-push-open', target);
      if (click !== latestClick) return;
      if (opened) return page.focus();
    }
    return self.clients.openWindow(target);
  }));
});
