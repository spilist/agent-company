import { inferPage } from './repository.generated.ts';
import { oneLine } from './messageText.ts';
import { labelOf } from './boardScope.ts';
import { addressOf, placeOf, threadTitle, type Listing, type Question } from './workspace.ts';

export const wikiAddress = (root: string, id: string) => `${root}?wiki=${encodeURIComponent(id)}`;
export const publication = <D extends Listing>(data: D, id: string): D['wiki']['publications'][number] | undefined => data.wiki.publications.find(p => p.state === 'published' && p.id === id);

export function conversation(data: Listing, root: string, id: string, question?: string) {
  const thread = data.threads.find(t => t.id === id);
  const label = thread ? undefined : labelOf(data, id);
  if (!thread && !label) return;
  const query = question ? `?decision=${encodeURIComponent(question)}` : '?conversation';
  return { title: thread ? threadTitle(data, thread) : oneLine(label!.title), href: addressOf(data, root, thread ? placeOf(data, thread) : label!.board, id) + query };
}

export function mentions(data: Listing, root: string, text: string, explicit = false) {
  const titles = new Map<string, string | null>();
  for (const page of data.wiki.publications) {
    if (page.state !== 'published' || !page.title || !text.includes(page.title)) continue;
    titles.set(page.title, titles.has(page.title) ? null : page.id);
  }
  const parts: { title: string; href?: string }[] = [];
  if (titles.size) {
    const names = [...titles.keys()].sort((a, b) => b.length - a.length).map(RegExp.escape);
    const pattern = new RegExp(`(?<![\\p{L}\\p{N}_])(?:${names.join('|')})(?![\\p{L}\\p{N}_])`, 'gu');
    let start = 0;
    for (const match of text.matchAll(pattern)) {
      const title = match[0];
      const id = titles.get(title);
      if (!inferPage(explicit, id != null)) continue;
      if (start < match.index) parts.push({ title: text.slice(start, match.index) });
      parts.push({ title, href: wikiAddress(root, id!) });
      start = match.index + title.length;
    }
    text = text.slice(start);
  }
  if (text) parts.push({ title: text });
  return parts;
}

export function subjects(data: Listing, root: string, question: Question) {
  const about = question.about;
  if (about?.kind === 'issue') return [{ title: about.id, href: about.id }];
  const links = mentions(data, root, question.body + '\n' + (question.grounds ?? ''), !!about).filter(p => p.href);
  if (links.length || !about) return links.filter((p, i) => links.findIndex(l => l.href === p.href) === i);
  if (about.kind === 'thread') {
    const link = conversation(data, root, about.id);
    return link ? [link] : [];
  }
  const page = publication(data, about.id);
  return page ? [{ title: page.title, href: wikiAddress(root, page.id) }] : [];
}

export async function wikiSource(endpoint: string, token: string, id: string, signal?: AbortSignal): Promise<string> {
  const timeout = AbortSignal.timeout(10000);
  const response = await fetch(`${endpoint}/wiki/${encodeURIComponent(id)}`, { headers: { Authorization: `Bearer ${token}` }, signal: signal ? AbortSignal.any([signal, timeout]) : timeout });
  const result = await response.json();
  if (!response.ok || typeof result.content !== 'string') throw new Error(result.error ?? 'The verified Markdown is unavailable.');
  return result.content;
}

export async function downloadWiki(endpoint: string, token: string, id: string, title: string) {
  const url = URL.createObjectURL(new Blob([await wikiSource(endpoint, token, id)], { type: 'text/markdown;charset=utf-8' }));
  const link = document.createElement('a'); link.href = url; link.download = `${title}.md`; link.click(); setTimeout(() => URL.revokeObjectURL(url), 1000);
}
