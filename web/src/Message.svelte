<script lang="ts">
  import { drawMessage, readMessage, type Link } from './messageText.ts';
  import { mentions } from './wikiLinks.ts';
  import type { readerLinks } from './readerLinks.ts';
  import type { Listing } from './workspace.ts';
  let { text, links, data, root = '', repo, names = false }: { text: string; links?: ReturnType<typeof readerLinks>; data?: Listing; root?: string; repo?: string | null; names?: boolean } = $props();
  const blocks = $derived(readMessage(text));
  const base = $derived(repo ? { repo, path: '' } : undefined);
  function parts(value: string): { title: string; link?: Link }[] {
    if (links) return names ? links.parts(value, base) : links.prose(value, repo);
    return data ? mentions(data, root, value).map(({ title, href }) => ({ title, link: href ? { href, title } : undefined })) : [{ title: value }];
  }
  function draw(node: HTMLElement) {
    const drawn = drawMessage(blocks, parts, target => links?.resolve(target, base, true));
    if (!node.firstChild) node.append(...drawn);
    else if (drawn.length !== node.childNodes.length || drawn.some((child, i) => !child.isEqualNode(node.childNodes[i]))) node.replaceChildren(...drawn);
  }
</script>
<div class="rich" {@attach draw}></div>
<style>
  .rich { white-space: normal; overflow-wrap: anywhere; min-width: 0; }
  .rich :global {
    p, h3, h4, h5, h6, td, th { white-space: pre-wrap; }
    :where(p, blockquote, pre, ul, ol, hr, h3, h4, h5, h6) { margin: 0; }
    h3, h4, h5, h6 { font-size: inherit; font-weight: 700; color: var(--fg); }.major { font-size: 1.13em; }
    strong { color: var(--fg); }
    ul, ol { padding-inline-start: var(--g10); }li + li { margin-top: var(--g0); }li > * + * { margin-top: var(--g1); }
    ol > .task > p:first-of-type { display: inline; }ol > .task > .check { position: static; }
    ul > .task { list-style: none; position: relative; }ul > .task > .check { position: absolute; right: 100%; margin: 0 var(--g2) 0 0; }.check + * { margin-top: 0; }
    blockquote { padding-inline-start: var(--g4); border-inline-start: 2px solid var(--line-strong); color: var(--fg-muted); }
    code { display: inline; font-size: .92em; background: var(--surface); border-radius: var(--r-s); padding: 0 var(--g1); margin: 0; }
    pre { padding: var(--g3) var(--g4); max-width: 100%; overflow-x: auto; overscroll-behavior-x: contain; background: var(--surface); border-radius: var(--r); white-space: pre; }
    pre code { background: none; padding: 0; overflow-wrap: normal; }
    pre[data-lang]::before { content: attr(data-lang); display: block; font: var(--fs-tag)/1.4 var(--sans); color: var(--dim); }
    .table { max-width: 100%; overflow-x: auto; overscroll-behavior-x: contain; }
    table { border-collapse: collapse; }td, th { border: 1px solid var(--line-strong); padding: var(--g1) var(--g3); vertical-align: top; text-align: start; overflow-wrap: normal; word-break: keep-all; }
    th { background: var(--surface); color: var(--fg); }.center { text-align: center; }.right { text-align: end; }
    hr { width: 100%; border: 0; border-top: 1px solid var(--line-strong); }
  }
  .rich > :global(* + *) { margin-top: var(--g4); }.rich > :global(* + .major) { margin-top: var(--g7); }
</style>
