import { codeReference, home, inferPage } from './repository.generated.ts';
import { oneLine } from './messageText.ts';
import { excerpt } from './publicationReading.ts';
import { conversation, mentions, subjects, wikiAddress } from './wikiLinks.ts';
import type { FoundMessage } from './find.ts';
import type { Question, Workspace } from './workspace.ts';

export const readThread = (root: string, id: string) => root + '?read=thread&id=' + encodeURIComponent(id);
export const readDecision = (root: string, id: string) => root + '?read=decision&id=' + encodeURIComponent(id);
type Link = { href: string; title: string };
const target = (href = '') => href.split(/&(?:source|section)=/)[0];
type File = { repo: string; path: string };
const documentPath = /\.(?:md|markdown|ya?ml)$/i;

export function documentPathOf(row: Workspace['links'][number]) {
  if (row.group === 'Prompts') return;
  return row.path?.match(/(?:^|.*\/)(docs\/.+)$/)?.[1];
}

export function documentAddress(data: Workspace | null, root: string, repo: string, path: string) {
  // Before the board arrives, repo-file enforces commander and registered checkout access.
  if (data && (data.actor !== 'commander' || !data.repositories.some(r => r.slug === repo && r.checkout))) return;
  if (!repo || !documentPath.test(path) || path.includes('\\') || path.split('/').some(p => !p || p.startsWith('.'))) return;
  return root + '?' + new URLSearchParams({ read: 'file', repo, path });
}

function decoded(value: string) {
  try { return decodeURIComponent(value); } catch { return ''; }
}

function github(remote: string | null) {
  return remote?.match(/^https:\/\/github\.com\/([^/]+\/[^/]+?)\/?$/i)?.[1].replace(/\.git$/, '').toLowerCase();
}

export function readerLinks(data: Workspace | null, root: string) {
  const repositories = data?.actor === 'commander' ? data.repositories.filter(r => r.checkout) : [];
  const files = new Map<string, Link>();
  const titles = new Map<string, Link | null>();
  const paths = new Map<string, Link | null>();
  const exact = new Map<string, Link>();
  const pages = data?.wiki.publications.filter(p => p.state === 'published') ?? [];
  function index(key: string, link: Link) {
    if (!key) return;
    titles.set(key, titles.has(key) && titles.get(key)?.href !== link.href ? null : link);
  }
  function file(repo: string, path: string, citation = '') {
    const href = documentAddress(data, root, repo, path);
    if (!href) return;
    return {
      href: href + (citation ? '&source=' + encodeURIComponent(citation) : ''),
      title: files.get(href)?.title ?? repo + ' · ' + path
    };
  }
  for (const row of data?.links ?? []) {
    if (!row.path || !row.repository) continue;
    const path = documentPathOf(row);
    const link = path && file(row.repository, path);
    if (!link) continue;
    link.title += row.text ? '\n' + row.text : '';
    files.set(link.href, link);
    index(row.title, link);
    index(path, link);
    index(path.split('/').at(-1)!, link);
    paths.set(path, paths.has(path) && paths.get(path)?.href !== link.href ? null : link);
    exact.set(row.path, link);
  }
  for (const page of pages) {
    const link = { href: wikiAddress(root, page.id), title: page.title + '\n' + excerpt(page) };
    exact.set(page.path, link);
    exact.set(page.id, link);
    if (page.head) index(page.title, link);
  }
  const threads = new Set([...data?.threads ?? [], ...data?.labels?.threads ?? [], ...data?.labels?.tasks.filter(t => t.open) ?? []].map(t => t.id));
  const questions = new Map(data?.questions.map(q => [q.id, q]));
  function record(id: string) {
    if (threads.has(id)) return { href: readThread(root, id), title: 'Conversation · ' + id };
    const question = questions.get(id);
    if (question) return { href: readDecision(root, id), title: oneLine(question.body, 300) };
    return exact.get(id);
  }
  function named(name: string) {
    const link = titles.get(name);
    if (inferPage(false, !!link)) return link!;
  }
  function documentLink(path: string, base?: File) {
    if (base) return file(base.repo, path);
    return paths.get(path) ?? undefined;
  }
  function located(link: Link | undefined, query: URLSearchParams, cited = false): Link | undefined {
    if (!link) return;
    const source = cited ? query.get('source') : null;
    const citation = source && destination(source, undefined, false)?.href === link.href + '&source=' + encodeURIComponent(source) ? '&source=' + encodeURIComponent(source) : '';
    const section = query.get('section');
    return { ...link, href: link.href + citation + (section ? '&section=' + encodeURIComponent(section) : '') };
  }
  function resolve(value: string, base?: File, explicit = false): Link | undefined {
    const link = destination(value, base, explicit);
    const fragment = decoded(value.split('#')[1] ?? '');
    return link && fragment && !link.href.includes('&section=') ? { ...link, href: link.href + '&section=' + encodeURIComponent(fragment) } : link;
  }
  function destination(value: string, base: File | undefined, explicit: boolean): Link | undefined {
    if (!value) return;
    const literal = record(value);
    if (literal) return literal;
    let url: URL;
    try { url = new URL(value, location.origin + root); } catch { return; }
    if (url.origin === 'https://github.com') {
      const match = url.pathname.match(/^\/([^/]+\/[^/]+)\/blob\/([^/]+)\/(.+)$/);
      if (!match) return;
      const repo = repositories.find(r => (github(r.remote) ?? (r.slug === home ? 'spilist/agent-company' : '')) === match[1].toLowerCase());
      return repo && file(repo.slug, decoded(match[3]), url.href);
    }
    if (url.origin !== location.origin) return;
    if (url.pathname.startsWith(root)) {
      const query = url.searchParams;
      const page = query.get('wiki');
      if (page) return located(exact.get(page) ?? named(page), query);
      const decision = query.get('decision');
      if (decision) return record(decision);
      if (query.get('read') === 'file') return located(file(query.get('repo') ?? '', query.get('path') ?? ''), query, true);
      const id = query.get('id');
      if (query.has('read') && id) return record(id);
      const last = decoded(url.pathname.split('/').at(-1) ?? '');
      if (threads.has(last)) return record(last);
    }
    if (/^(?:[a-z]+:|\/\/|#)/i.test(value)) return;
    const path = decoded(value.split(/[?#]/)[0]);
    if (!documentPath.test(path)) return record(path) ?? named(path);
    if (explicit && !base) return documentLink(path.replace(/^\.\//, ''));
    if (!base && titles.has(path)) return named(path);
    if (exact.has(path)) return exact.get(path);
    const repo = base?.repo ?? home;
    const prefix = base && !path.startsWith('/') ? base.path.split('/').slice(0, -1) : [];
    for (const part of path.split('/')) {
      if (!part || part === '.') continue;
      if (part === '..') { if (!prefix.pop()) return; }
      else prefix.push(part);
    }
    return file(repo, prefix.join('/'));
  }

  const names = [...titles.keys(), ...exact.keys()].sort((a, b) => b.length - a.length).map(RegExp.escape);
  const known = names.length ? names.join('|') : '(?!)';
  const reference = String.raw`https?://[^\s<>"']+|(?<![\p{L}\p{N}_/])(?:\?(?:wiki=[\w-]+|read=file)(?:&[^\s<>"']*)?|docs/[\p{L}\p{N} _./()-]+?\.(?:md|yaml)`;
  const pattern = new RegExp(String.raw`${reference}|${known}|(?:ws-|ask-|publish-)[\w-]+)(?![\p{L}\p{N}_])`, 'gu');
  const explicitPattern = new RegExp(String.raw`${reference})(?![A-Za-z0-9_])`, 'gu');
  function parts(text: string, base?: File, explicit = false) {
    const result: { title: string; link?: Link }[] = [];
    let start = 0;
    for (const match of text.matchAll(explicit ? explicitPattern : pattern)) {
      const title = /^(?:https?:|\?)/.test(match[0]) ? match[0].replace(/[)\]}.,;:!?]+$/, '') : match[0];
      const link = title.startsWith('docs/') ? documentLink(title, base)
        : record(title) ?? (titles.has(title) ? named(title) : resolve(title, base));
      if (!link && !explicit) continue;
      if (start < match.index) result.push({ title: text.slice(start, match.index) });
      result.push({ title, link });
      start = match.index + title.length;
    }
    if (start < text.length) result.push({ title: text.slice(start) });
    return result;
  }
  function prose(text: string, repo?: string | null): { title: string; link?: Link }[] {
    return parts(text, repo ? { repo, path: '' } : undefined, true).flatMap(part => 'link' in part || !data ? [part]
      : part.title.split(/(https?:\/\/[^\s<>"']+|(?<![\p{L}\p{N}_/])\/[^\s<>"']+)/u).flatMap((piece, i) => i % 2 || !piece ? [{ title: piece }]
        : mentions(data, root, piece).map(({ title, href }) => href ? { title, link: { href, title } } : { title })).filter(p => p.title));
  }
  function decisionLinks(q: Question) {
    if (data && q.about) return subjects(data, root, q);
    const found = new Map<string, string>();
    for (const part of parts(q.body + '\n' + (q.grounds ?? ''))) {
      if (part.link) found.set(part.link.href, part.title);
    }
    return [...found].map(([href, title]) => ({ href, title }));
  }
  function render(html: string, base?: File, explicit = false) {
    const template = document.createElement('template');
    template.innerHTML = html;
    const targets = new Set<string>();
    function connect(a: HTMLAnchorElement, link: Link) {
      a.href = link.href;
      a.title = link.title;
      a.dataset.reader = '';
      targets.add(target(link.href));
    }
    for (const a of template.content.querySelectorAll('a')) {
      const link = resolve(a.getAttribute('href') ?? a.dataset.reference ?? '', base, explicit);
      if (link && !a.closest('pre')) connect(a, link);
    }
    const walker = document.createTreeWalker(template.content, NodeFilter.SHOW_TEXT);
    const nodes: Text[] = [];
    while (walker.nextNode()) {
      const node = walker.currentNode as Text;
      if (!node.parentElement?.closest('a,pre,h1,h2,h3,h4,h5,h6')) nodes.push(node);
    }
    function inline(text: string) {
      const value = text.trim();
      const path = /^((?:\.\.?\/|(?![A-Z]\/)[\w-]+\/)[\p{L}\p{N} _./()-]+?\.(?:md|markdown|ya?ml))(?::\d+(?:[-–]\d+)?)?$/u.exec(value)?.[1];
      const name = path?.replace(/^\.\//, '') ?? value;
      if (explicit && !base && path) return [{ title: text, link: documentLink(name, base) }];
      const literal = record(name);
      switch (codeReference(!!base, !!path, !!literal || titles.has(name))) {
        case 'path': {
          const link = base && path?.startsWith('.') ? resolve(path, base) : file(base?.repo ?? home, name);
          return [{ title: text, link }];
        }
        case 'name': return explicit ? [{ title: text }] : [{ title: text, link: literal ?? named(name) }];
        case 'scan': return parts(text, base, explicit);
      }
    }
    for (const node of nodes) {
      const text = node.data;
      const matches = node.parentElement?.tagName === 'CODE' ? inline(text) : parts(text, base, explicit);
      if (!matches.some(part => part.link)) continue;
      node.replaceWith(...matches.map(({ title, link }) => {
        if (!link) return title;
        const anchor = document.createElement('a');
        anchor.textContent = title;
        connect(anchor, link);
        return anchor;
      }));
    }
    return { html: template.innerHTML, targets };
  }

  const articles = new Map<string, ReturnType<typeof render>>();
  function article(html: string) {
    if (!articles.has(html)) articles.set(html, render(html));
    return articles.get(html)!;
  }
  function backlinks(address: string, found: FoundMessage[] = []) {
    const incoming = new Map<string, string>();
    for (const page of pages) {
      if (page.html == null || page.observation !== 'matching') continue;
      const href = wikiAddress(root, page.id);
      if (href !== address && article(page.html).targets.has(address)) {
        incoming.set(href, page.title + (page.head ? '' : ' · Earlier publication'));
      }
    }
    const names = (text: string) => parts(text).some(part => part.link && target(part.link.href) === address);
    for (const row of found) {
      const page = pages.find(p => p.id === row.page && p.observation === 'matching'), href = page && wikiAddress(root, page.id);
      if (href && href !== address && names(row.text)) incoming.set(href, page.title + (page.head ? '' : ' · Earlier publication'));
    }
    const page = pages.find(p => wikiAddress(root, p.id) === address);
    if (data && page) {
      for (const q of questions.values()) {
        if (decisionLinks(q).some(link => target(link.href) === address)) incoming.set(readDecision(root, q.id), 'Decision · ' + oneLine(q.body));
      }
      for (const message of [...data.comments, ...found.flatMap(({ id, thread, text: body }) => id ? [{ id, thread, body }] : [])]) {
        const question = questions.get(message.id);
        if (question && !question.about && names(message.body)) incoming.set(readDecision(root, question.id), 'Decision · ' + oneLine(question.body));
        if (question || (!message.body.includes(page.title) && !message.body.includes(page.id))) continue;
        const href = readThread(root, message.thread);
        if (incoming.has(href) || !names(message.body)) continue;
        const source = conversation(data, root, message.thread);
        if (source) incoming.set(href, 'Conversation · ' + source.title);
      }
    }
    return [...incoming].map(([href, title]) => ({ href, title }));
  }
  return { render, article, backlinks, resolve, parts, prose, decisionLinks };
}
