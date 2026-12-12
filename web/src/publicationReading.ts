import { publication } from './wikiLinks.ts';
import type { Publication, Workspace } from './workspace.ts';

function key(root: string, actor: string, page: Publication) {
  return 'ac.read.' + JSON.stringify([root, actor, page.id, page.digest]);
}

export function rememberReading(data: Workspace, root: string, id: string) {
  const page = publication(data, id);
  if (page?.observation !== 'matching' || page.html == null) return;
  const name = key(root, data.actor, page);
  function record() {
    if (document.hidden) return;
    try { localStorage.setItem(name, '1'); }
    catch { /* @recovery Reading still works without browser storage. */ }
  }
  record();
  document.addEventListener('visibilitychange', record);
  return () => document.removeEventListener('visibilitychange', record);
}

export function unread(root: string, actor: string, page: Publication) {
  try { return localStorage.getItem(key(root, actor, page)) === null; }
  catch { return false; }
}

export function publicationLabel(page: Publication) {
  if (page.observation !== 'matching' || page.html == null) return 'Unavailable';
  const status = page.current ? page.status : page.status.replace(/^In progress · /, '');
  return status.split(' · ')[0];
}

export function excerpt(page: Publication) {
  if (page.observation !== 'matching' || page.html == null) return 'Verified text unavailable';
  const template = document.createElement('template');
  template.innerHTML = page.html;
  const prose = template.content.querySelector('p, li, blockquote') ?? template.content;
  return prose.textContent?.trim().split('\n')[0] || page.decisions[0]?.question_body || 'No preview available';
}
