<script lang="ts">
  import { untrack } from 'svelte';
  import { documentAddress, readDecision, readThread, type readerLinks } from './readerLinks.ts';
  import { repositoryRequest } from './repositoryRequest.ts';
  import Message from './Message.svelte';
  import { oneLine } from './messageText.ts';
  import CopyMarkdown from './CopyMarkdown.svelte';
  import ReaderRecord from './ReaderRecord.svelte';
  import WikiContents from './WikiContents.svelte';
  import { publicationLabel, rememberReading } from './publicationReading.ts';
  import ReviewEvidence from './ReviewEvidence.svelte';
  import Notice from './Notice.svelte';
  import Rest from './Rest.svelte';
  import { covers } from './boardScope.ts';
  import { findMessages, heard, type FoundMessage } from './find.ts';
  import { conversation, publication, wikiAddress, wikiSource } from './wikiLinks.ts';
  import type { Workspace } from './workspace.ts';
  let { root, data, id, download, disabled, reader }: {
    root: string; data: Workspace | null; id: string; download: (id: string, title: string) => Promise<void>; disabled: boolean; reader?: {
      url: URL; origin?: 'Files' | 'Links' | 'Back'; depth: number; links: ReturnType<typeof readerLinks>; token: string; boardFailed: boolean; loadImage: (id: string) => Promise<string>; ready: (el: HTMLElement) => void | (() => void);
      back: boolean; forward: boolean;
    };
  } = $props();
  const full = $derived(!!reader);
  const query = $derived(reader?.url.searchParams);
  const isFile = $derived(query?.get('read') === 'file');
  const page = $derived(data && !isFile ? publication(data, id) : undefined);
  const path = $derived(query?.get('path') ?? '');
  const repo = $derived(query?.get('repo') ?? '');
  const citation = $derived(query?.get('source'));
  const address = $derived(isFile ? documentAddress(data, root, repo, path) : wikiAddress(root, id));
  const cited = $derived(!reader?.token || !data ? '' : isFile ? path && `${path}\n${encodeURIComponent(path)}` : page ? `${page.id}\n${page.title}` : '');
  const said = $derived(cited && data ? heard(data) + data.wiki.publications.map(p => `${p.id}:${p.state}`).join() : '');
  let found = $state.raw<{ cited: string; rows?: FoundMessage[] }>();
  const mentions = $derived(found?.cited === cited ? found : undefined);
  const incoming = $derived(reader && address && (isFile || page) ? reader.links.backlinks(address, mentions?.rows) : []);
  $effect(() => {
    const text = cited, key = token;
    void said;
    if (!text || !key) return;
    const controller = new AbortController();
    void findMessages(root, key, text, controller.signal, isFile ? 'pages' : 'all').then(rows => { found = { cited: text, rows }; }, () => { if (!controller.signal.aborted && untrack(() => !mentions?.rows)) found = { cited: text }; });
    return () => controller.abort();
  });
  let file = $state.raw<{ html?: string; text?: string; error?: string }>();
  const title = $derived(isFile ? path.split('/').at(-1)?.replace(/\.md$/i, '') : page?.title);
  const html = $derived(isFile ? file?.html : page?.observation === 'matching' ? page.html : null);
  let selectedLinks = $state.raw<ReturnType<typeof readerLinks>>();
  const content = $derived(html && reader
    ? (isFile ? (selectedLinks ?? reader.links).render(html, { repo, path }) : reader.links.article(html)).html : html);
  const token = $derived(reader?.token);
  const unreadDigest = $derived(token && !query?.has('read') && content && !data?.read_publications?.includes(id) && page?.digest);
  $effect(() => {
    if (token && unreadDigest) return rememberReading(root, token, id, unreadDigest);
  });
  const wikiKey = $derived(full && !isFile && page?.observation === 'matching' && page.html != null ? page.id + '\n' + page.digest : '');
  let wikiText = $state.raw<{ key: string; text: string }>();
  let prefetch: { key: string; read: Promise<string> } | undefined;
  const wikiCopy = $derived.by(() => {
    if (wikiText && wikiText.key === wikiKey) return wikiText.text;
    const key = wikiKey;
    return (signal: AbortSignal) => prefetch?.key === key ? prefetch.read.catch(() => wikiSource(root.replace(/\/$/, '') + '/api', token ?? '', id, signal))
      : wikiSource(root.replace(/\/$/, '') + '/api', token ?? '', id, signal);
  });
  $effect(() => {
    const key = wikiKey;
    if (!key || !token) return;
    const controller = new AbortController();
    const read = wikiSource(root.replace(/\/$/, '') + '/api', token, key.split('\n')[0], controller.signal);
    prefetch = { key, read };
    void read.then(text => { if (!controller.signal.aborted) wikiText = { key, text }; }, () => {});
    return () => { controller.abort(); if (prefetch?.read === read) prefetch = undefined; };
  });
  let source = $state(false);
  let headings = $state.raw<HTMLElement[]>([]);
  $effect(() => {
    if (!isFile || !token) return;
    if (!address) {
      file = { error: 'Document unavailable.' };
      return;
    }
    const controller = new AbortController();
    const { signal } = controller;
    void repositoryRequest(root, token, repo, 'repo-file', { path }, signal).then(result => {
      if (!signal.aborted) file = { html: String(result.html ?? ''), text: typeof result.text === 'string' ? result.text : undefined };
    }).catch(cause => {
      if (!signal.aborted) file = { error: cause instanceof Error ? cause.message : String(cause) };
    });
    return () => controller.abort();
  });

  // Keep the rendered passage stable during selection, even if the board adds links.
  function preserveSelection(article: HTMLElement) {
    if (!isFile) return;
    function changed() {
      const selection = document.getSelection();
      if (selection && !selection.isCollapsed && selection.containsNode(article, true)) selectedLinks ??= reader?.links;
      else selectedLinks = undefined;
    }
    document.addEventListener('selectionchange', changed);
    return () => document.removeEventListener('selectionchange', changed);
  }

  function outline(article: HTMLElement) {
    if (!full) return;
    const sections = Array.from(article.querySelectorAll<HTMLElement>('h1, h2, h3, h4, h5, h6')).filter(h => h.textContent?.trim());
    const first = sections[0];
    if (first?.tagName === 'H1' && first.textContent?.trim() === title) {
      first.hidden = true;
      sections.shift();
    }
    headings = sections;
    return () => { headings = []; };
  }

  function diagrams(article: HTMLElement) {
    const blocks = article.querySelectorAll('pre > code.language-mermaid:only-child');
    if (!blocks.length) return;
    const controller = new AbortController();
    const { signal } = controller;
    const renderer = import('./wikiDiagram');
    for (const code of blocks) {
      const pre = code.parentElement!;
      void renderer.then(({ draw }) => draw(pre, signal)).catch(() => {
        if (!signal.aborted) {
          const notice = document.createElement('span');
          notice.className = 'notice-item';
          notice.setAttribute('data-notice', 'wiki-diagram-error');
          notice.setAttribute('role', 'status');
          notice.textContent = 'Could not draw this diagram. Showing the source.\n';
          pre.prepend(notice);
        }
      });
    }
    return () => controller.abort();
  }
</script>
<div data-sveltekit-reload class:board-stack={full} class:reader={full} class:outlined={headings.length > 1}>
  {#if reader}
    <nav aria-label="Wiki navigation">
      {#if reader.origin && reader.origin !== 'Links'}
        <button onclick={() => history.go(-1 - (reader?.depth ?? 0))}>← {reader.origin}</button>
      {:else if reader.origin}
        <a href={root + '?links'} onclick={e => {
          if (e.button || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
          e.preventDefault();
          history.go(-1 - (reader?.depth ?? 0));
        }}>← Links</a>
      {:else}<a data-sveltekit-reload href={root + '?links'}>← Links</a>{/if}
      {#if reader.back || reader.forward}
        <div>
          <button aria-label="Back" title="Back" disabled={!reader.back} onclick={() => history.back()}>←</button>
          <button aria-label="Forward" title="Forward" disabled={!reader.forward} onclick={() => history.forward()}>→</button>
        </div>
      {/if}
      {#if page}<a data-reader href={readThread(root, page.thread)}>Conversation</a>{/if}
    </nav>
    {#if headings.length > 1}<WikiContents {headings} />{/if}
  {/if}
  {#snippet markdown()}
    {#if content}
      {#key content}<div class="markdown" {@attach preserveSelection} {@attach outline} {@attach diagrams}>{@html content}</div>{/key}
    {/if}
  {/snippet}
  {#if reader && isFile}
    <article tabindex="-1" aria-label="Repository document" {@attach file && !file.error ? reader.ready : undefined}>
      <p class="status">Checkout · {repo} / {path}</p>
      {#if citation && reader.links.resolve(citation)?.href.startsWith(address + '&source=' + encodeURIComponent(citation))}
        <a href={citation}>Cited version on GitHub ↗</a>
      {/if}
      <h1>{title}</h1>
      {#if file?.text !== undefined}<CopyMarkdown source={file.text} />{/if}
      {#if content && file?.text !== undefined}<button onclick={() => source = !source}>{source ? 'Preview' : 'Source'}</button>{/if}
      {#if reader.origin === 'Files' && data?.files}<a href={data.files}>변경사항 보기</a>{/if}
      {#if !file}<Notice id="wiki-loading" class="wiki-status">Loading…</Notice>
      {:else if file.error}<Notice id="wiki-file-error">{file.error}</Notice>
      {:else if content && !source}{@render markdown()}
      {:else}<pre>{file.text}</pre>{/if}
    </article>
  {:else if reader && data && query?.has('read')}
    <article tabindex="-1" {@attach reader.ready}><ReaderRecord {data} {root} url={reader.url} links={reader.links} loadImage={reader.loadImage} /></article>
  {:else if page?.observation === 'matching' && page.html == null}
    {#if data && !covers(data, page.thread)}<Rest {data} thread={page.thread} />{:else}<Notice id="wiki-loading" class="wiki-status">Loading…</Notice>{/if}
  {:else if data && page}
    <article class="publication" aria-label="Published conclusion" tabindex="-1" {@attach reader?.ready}>
      {#if full && page.head}
        {#if !page.current || page.progress}<Notice id="wiki-publication-warning" class={`wiki-status${page.current ? '' : ' wiki-warning'}`}>{publicationLabel(page)}</Notice>{/if}
      {:else}
        <Notice id="wiki-publication-warning" class={`wiki-status${page.current ? '' : ' wiki-warning'}`}>{#if !page.head}Earlier publication · {/if}{page.status}{#if page.progress}{" · the accepted task settles it"}{/if}</Notice>
      {/if}
      {#if full}<h1>{page.title}</h1>{#if wikiKey && token}<CopyMarkdown source={wikiCopy} />{/if}{:else}<h3><a data-sveltekit-reload data-reader href={wikiAddress(root, page.id)}>{page.title} ↗</a></h3>{/if}
      {#if page.observation === 'matching' && page.html != null}
        {@render markdown()}
        {#if page.decisions?.length}
          <section aria-label="Decisions Made">
            <h2>Decisions Made</h2>
            {#each page.decisions as decision (decision.question)}
              {@const source = conversation(data, root, decision.thread, decision.question)}
              <div class="answer">
                <strong>{#if source}<a data-reader={full ? true : undefined} data-sveltekit-reload href={full ? readDecision(root, decision.question) : source.href}>{oneLine(decision.question_body)}</a>{:else}{oneLine(decision.question_body)}{/if}</strong>
                <Message text={decision.answer_body} {data} {root} />
              </div>
            {/each}
          </section>
        {/if}
      {:else}<p>The file no longer matches the reviewed conclusion.</p>{/if}
      {#if page.problem}<Notice id="wiki-page-problem">{page.problem}</Notice>{/if}
      {#if full}<Rest {data} thread={page.thread} />{/if}
      <details><summary>Adoption evidence</summary>{#if full && page.head}<p>{page.status}</p>{/if}<p>Published by {page.publisher} · {page.basis ? `covers ${page.basis.coverage.count} messages` : 'Coverage unknown'}</p><p>Original authority: {page.authority?.kind ?? 'Legacy record'} {page.authority?.id ?? ''}</p><code>{page.path}</code><code>{page.digest}</code><ReviewEvidence {data} proposal={data.wiki.proposals.find(p => p.id === page.proposal)} /></details>
      <button disabled={disabled || page.observation !== 'matching'} onclick={() => void download(page.id, page.title)}>Download Markdown ↗</button>
    </article>
  {:else if data}
    <Notice id="wiki-not-found" class="wiki-status">Published page not found.</Notice>
  {:else if !reader?.boardFailed}
    <Notice id="wiki-loading" class="wiki-status">Loading…</Notice>
  {/if}
  {#if incoming.length || (cited && !mentions?.rows)}
    <section aria-label="Linked from" class="incoming">
      <h2>Linked from</h2>
      {#each incoming as link (link.href)}<a data-reader href={link.href}>{link.title}</a>{/each}
      {#if cited && !mentions}<p class="muted">{isFile ? 'Searching every page…' : 'Searching every page and message…'}</p>{:else if cited && !mentions?.rows}<p class="muted">Only what is loaded here was searched.</p>{/if}
    </section>
  {/if}
</div>
<style>
  .reader { display: grid; grid-template-columns: minmax(0, 1fr); max-width: var(--width-reading); margin: 0 auto; padding-top: 0; }
  .reader :global(:is(h1, h2, h3, h4, h5, h6)) { word-break: keep-all; text-wrap: balance; }
  .reader article { min-width: 0; grid-column: 1; padding-top: var(--g5); }
  .reader :global(.markdown :is(h1, h2, h3, h4, h5, h6)) { scroll-margin-top: calc(2 * var(--tap) + var(--g7)); }
  @media (min-width: 900px) {
    .outlined { grid-template-columns: minmax(0, 1fr) var(--width-outline); max-width: var(--width-reader); column-gap: var(--g12); }
    .reader :global(.markdown :is(h1, h2, h3, h4, h5, h6)) { scroll-margin-top: calc(var(--tap) + var(--g7)); }
  }
  nav { display: grid; grid-template-columns: 1fr auto 1fr; grid-column: 1 / -1; position: sticky; top: 0; z-index: 2; background: var(--bg); box-shadow: inset 0 -1px var(--line); }
  nav a { display: flex; align-items: center; min-height: var(--tap); }
  nav a:first-child { justify-self: start; }
  nav a:last-child:not(:first-child) { grid-column: 3; justify-self: end; }
  nav div { display: flex; }
  nav button { background: none; min-width: var(--tap); font-size: var(--fs-title); }
  article { overflow-wrap: anywhere; }
  article:focus { outline: none; }
  .incoming { grid-column: 1; margin-top: var(--g9); border-top: 1px solid var(--line); overflow-wrap: anywhere; }
  .incoming a { display: block; padding: var(--g4) 0; }
  pre { white-space: pre-wrap; }
  h1, h2, h3 { font-size: var(--fs-title); line-height: 1.4; margin: var(--g4) 0 var(--g8); }
  h1 { font-size: calc(var(--fs-read) * 1.6); }
  h3 { font-size: var(--fs-read); }
  .status { color: var(--fg-muted); font-size: var(--fs-meta); }
  :global(.wiki-status) { color: var(--fg-muted); font-size: var(--fs-meta); }
  :global(.wiki-warning) { color: var(--need); }
  .markdown, .answer { font: var(--fs-read)/1.8 var(--sans); color: var(--prose); }
  .markdown :global(pre) { white-space: pre-wrap; }
  .markdown :global(table) { overflow-wrap: normal; display: block; overflow-x: auto; border-collapse: collapse; }
  .markdown :global(:is(td, th)) { padding: var(--g2) var(--g3); border: 1px solid var(--line-strong); text-align: left; }
  .markdown :global(:is(h2, h3)) { margin-top: var(--g10); line-height: 1.4; }
  .answer { white-space: pre-wrap; border-top: 1px solid var(--line); padding-top: var(--g5); }
  details { margin: var(--g9) 0; font-size: var(--fs-meta); }
  summary { cursor: pointer; line-height: 1.6; }
  code { display: block; font-size: var(--fs-tag); margin: var(--g4) 0; }
  button { min-height: var(--tap); }
</style>
