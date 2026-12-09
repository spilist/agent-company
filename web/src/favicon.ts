/** The favicon of overlord's family, with its bottom-right dot while a decision waits for the viewer. */
const BADGE = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><defs><mask id="m"><rect width="32" height="32" fill="#fff"/><circle cx="23" cy="23" r="11.5" fill="#000"/></mask></defs><g mask="url(#m)"><rect width="32" height="32" rx="7" fill="#0e1013"/><rect x="5" y="7" width="22" height="6.5" rx="3.25" fill="#4da3ff" opacity="0.65"/><rect x="5" y="18.5" width="16" height="6.5" rx="3.25" fill="#f5a623" opacity="0.65"/></g><circle cx="23" cy="23" r="9" fill="#ff3b30"/></svg>';
let plain = '';
export function updateFavicon(waiting: boolean): void {
  let link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
  if (!link) { link = document.createElement('link'); link.rel = 'icon'; link.type = 'image/svg+xml'; document.head.append(link); }
  plain ||= link.href;
  link.href = waiting ? `data:image/svg+xml,${encodeURIComponent(BADGE)}` : plain;
}
