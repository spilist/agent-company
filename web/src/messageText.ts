import { parseMarkdown, type Block, type Inline, type Item } from '../../vendor/overlord/web/src/markdown';

export type Link = { href: string; title: string };
type Parts = (text: string) => { title: string; link?: Link }[];

const documented = /^\?|\.(?:md|markdown|ya?ml)(?:[?#]|$)/i;
const words = (nodes: Inline[]): string => nodes.map(n => n.t === 'file' && n.raw && !documented.test(n.target ?? n.path) ? n.raw : 'c' in n ? words(n.c) : 'v' in n ? n.v : '').join('');
const box = (checked: boolean) => checked ? '☑' : '☐';
const markOf = ({ mark, checked }: Item) => checked === null ? `${mark} ` : `${mark} ${box(checked)} `;

export const readMessage = (text: string) => parseMarkdown(text, true);

function lines(blocks: Block[]): string[] {
  return blocks.flatMap(b => {
    switch (b.t) {
      case 'p': case 'heading': return words(b.c).split('\n');
      case 'code': return b.v.split('\n');
      case 'quote': return lines(b.c);
      case 'list': return b.items.flatMap(item => {
        const [first = '', ...rest] = lines(item.c);
        return [markOf(item) + first, ...rest];
      });
      case 'table': return [b.head, ...b.rows].map(row => row.map(words).join(' · '));
      default: return [];
    }
  }).map(line => line.trim().replace(/\s+/g, ' ')).filter(Boolean);
}

export const oneLine = (body: string, limit = Infinity) => lines(readMessage(body.trim().slice(0, limit * 6))).join(' ').slice(0, limit);
export const firstLine = (body: string) => lines(readMessage(body))[0] ?? '';

function element(tag: string, children: (Node | string)[] = [], attributes: Record<string, string | undefined> = {}) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) if (value) node.setAttribute(name, value);
  node.append(...children);
  return node;
}

export function drawMessage(blocks: Block[], parts: Parts, resolve: (target: string) => Link | undefined) {
  const reader = (link: Link, children: (Node | string)[]) => element('a', children, { href: link.href, title: link.title, 'data-reader': 'true', 'data-sveltekit-reload': 'true' });
  const said = (value: string, inside: boolean) => inside ? [value] : parts(value).map(({ title, link }) => link ? reader(link, [title]) : title);
  function inlines(nodes: Inline[], inside = false): (Node | string)[] {
    return nodes.flatMap(n => {
      if (n.t === 'text') return said(n.v, inside);
      if (n.t === 'code') return element('code', said(n.v, inside));
      if (n.t === 'strong' || n.t === 'em' || n.t === 'del') return element(n.t, inlines(n.c, inside));
      if (n.t !== 'link' && n.t !== 'file') return [];
      if (inside) return n.t === 'file' && n.raw ? n.raw : inlines(n.c, true);
      const known = resolve(n.t === 'link' ? n.href : n.target ?? n.path);
      if (known) return reader(known, inlines(n.c, true));
      return n.t === 'link' ? element('a', inlines(n.c, true), { href: n.href, target: '_blank', rel: 'noopener noreferrer' }) : n.raw ?? words(n.c);
    });
  }
  function block(b: Block): Node[] {
    switch (b.t) {
      case 'p': return [element('p', inlines(b.c))];
      case 'heading': return [element(`h${Math.min(6, b.level + 2)}`, inlines(b.c), { class: b.level < 3 ? 'major' : undefined })];
      case 'code': return [element('pre', [element('code', said(b.v, false))], { 'data-lang': b.lang })];
      case 'quote': return [element('blockquote', b.c.flatMap(block))];
      case 'hr': return [element('hr')];
      case 'list': return [element(b.ordered ? 'ol' : 'ul', b.items.map(item => element('li', [element('span', item.checked === null ? [markOf(item)] : [`${item.mark} `, element('span', [box(item.checked)], { role: 'img', 'aria-label': item.checked ? 'Done' : 'Not done' }), ' '], { class: 'mark' }), ...item.c.flatMap(block)])), { role: 'list' })];
      case 'table': {
        const row = (tag: string, cells: Inline[][]) => element('tr', cells.map((cell, i) => element(tag, inlines(cell), { class: b.align[i] || undefined })));
        return [element('div', [element('table', [element('thead', [row('th', b.head)]), element('tbody', b.rows.map(cells => row('td', cells)))])], { class: 'table' })];
      }
      case 'math': return [];
    }
  }
  return blocks.flatMap(block);
}
