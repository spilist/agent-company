import { oneLine } from './messageText.ts';
import type { Publication } from './workspace.ts';

export function rememberReading(root: string, token: string, id: string, digest: string) {
  let saving = false;
  async function record() {
    if (document.hidden || saving) return;
    saving = true;
    try {
      const response = await fetch(root + 'api/wiki/' + encodeURIComponent(id) + '/read', {
        method: 'PUT', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
        body: JSON.stringify({ digest }), keepalive: true, signal: AbortSignal.timeout(15000)
      });
      if (response.ok) document.removeEventListener('visibilitychange', record);
    } catch { /* @recovery Reading stays available. Retry when the tab becomes visible again. */ }
    finally { saving = false; }
  }
  document.addEventListener('visibilitychange', record);
  void record();
  return () => document.removeEventListener('visibilitychange', record);
}

export const unsent = (page: Publication) => page.html === undefined && page.observation === 'matching' && page.state === 'published';

export function publicationLabel(page: Publication) {
  if (unsent(page)) return 'Loading…';
  if (page.observation !== 'matching' || page.html == null) return 'Unavailable';
  const status = page.current ? page.status : page.status.replace(/^In progress · /, '');
  return status.split(' · ')[0];
}

export function excerpt(page: Publication) {
  if (unsent(page)) return 'Loading…';
  if (page.observation !== 'matching' || page.html == null) return 'Verified text unavailable';
  const template = document.createElement('template');
  template.innerHTML = page.html;
  const prose = template.content.querySelector('p, li, blockquote') ?? template.content;
  return prose.textContent?.trim().split('\n')[0] || oneLine(page.decisions?.[0]?.question_body ?? '') || 'No preview available';
}
