<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { FileError, FilesClient, fileSelection, type FileEntry, type FileListing, type FileRef, type FileRoots, type FileText } from './files.ts';
  let { files, selection, online, observation, origin, navigate, close, disconnect, reconnect }: {
    files: FilesClient; selection: FileRef; online: boolean; observation: number; origin: boolean;
    navigate: (reference: FileRef) => void; close: () => void; disconnect: () => void; reconnect: () => void;
  } = $props();
  interface View { entry: FileEntry | null; listing: FileListing | null; text: FileText | null; url: string; scroll: number; changed: boolean; message: string }
  const empty = (): View => ({ entry: null, listing: null, text: null, url: '', scroll: 0, changed: false, message: '' });
  let view = $state<View>(empty());
  let roots = $state<FileRoots | null>(null);
  let busy = $state(false);
  let source = $state(false);
  let body: HTMLDivElement;
  let heading: HTMLHeadingElement;
  let generation = 0;
  let currentKey = '';
  const cache = new Map<string, View>();
  const root = $derived(roots?.roots.find(r => r.id === selection.root));
  const key = (ref: FileRef) => JSON.stringify([ref.root, ref.path]);
  function message(cause: unknown) { return cause instanceof Error ? cause.message : String(cause); }
  function superseded(cause: unknown) { return cause instanceof FileError && cause.code === 'superseded'; }
  function remember() { if (currentKey) { view.scroll = body?.scrollTop ?? 0; cache.set(currentKey, view); } }
  async function choose(ref: FileRef) {
    remember(); currentKey = key(ref); const turn = ++generation; busy = false;
    view = cache.get(currentKey) ?? empty(); source = false;
    await tick(); if (turn !== generation) return; if (body) body.scrollTop = view.scroll;
    heading?.focus({ preventScroll: true });
    if (!roots && online) { try { const exposed = await files.roots(); if (turn !== generation) return; roots = exposed; } catch (cause) { if (turn === generation && !superseded(cause)) view.message = message(cause); return; } }
    if (!ref.root) return;
    if (!view.entry) await load(); else await inspect();
    if (ref.anchor && key(ref) === currentKey) { await tick(); document.getElementById(`file-${ref.anchor}`)?.scrollIntoView({ block: 'start' }); }
  }
  async function load() {
    if (!online || !selection.root) return;
    const turn = ++generation; const ref = { ...selection }; busy = true;
    try {
      const exposed = await files.roots(); if (turn !== generation) return; roots = exposed;
      const entry = await files.read<FileEntry>('entry', { root: ref.root, path: ref.path });
      let listing: FileListing | null = null; let text: FileText | null = null; let url = ''; let notice = '';
      if (entry.kind === 'directory') listing = await files.read<FileListing>('list', { root: ref.root, path: ref.path });
      else if (entry.kind !== 'unsupported') {
        url = await files.bytes(entry);
        if (entry.kind === 'markdown' || entry.kind === 'text') {
          try { text = await files.text(entry); }
          catch (cause) { if (cause instanceof FileError && ['large_text', 'encoding'].includes(cause.code)) notice = cause.message; else throw cause; }
        }
      }
      if (turn !== generation) return;
      view = { entry: listing?.entry ?? entry, listing, text, url, scroll: 0, changed: false, message: notice };
      cache.set(currentKey, view); await tick(); if (body) body.scrollTop = 0;
    } catch (cause) { if (turn === generation && !superseded(cause)) { view.message = message(cause); if (cause instanceof FileError && cause.code === 'changed') view.changed = true; if (cause instanceof FileError && cause.code === 'authentication') view.url = ''; } }
    finally { if (turn === generation) busy = false; }
  }
  async function inspect() {
    if (!online || !view.entry || busy) return;
    const turn = generation; const previous = view.entry;
    try {
      const exposed = await files.roots(); if (turn !== generation) return; roots = exposed;
      const entry = await files.read<FileEntry>('entry', { root: previous.reference.root, path: previous.reference.path });
      if (turn !== generation) return;
      if (entry.version !== previous.version) view.changed = true;
      else {
        view.entry = entry;
        if (!view.changed && entry.kind !== 'directory' && entry.kind !== 'unsupported') {
          const url = await files.bytes(entry);
          if (turn === generation && !view.changed) {
            if (view.text && url !== view.url) view.text = files.rebind(view.text, url);
            view.url = url;
          }
        }
      }
    } catch (cause) { if (turn === generation && !superseded(cause)) { view.message = message(cause); if (cause instanceof FileError && cause.code === 'authentication') view.url = ''; } }
  }
  async function more() {
    if (!view.listing?.next || !online) return;
    const turn = generation; busy = true;
    try {
      const page = await files.read<FileListing>('list', { root: selection.root, path: selection.path, cursor: view.listing.next });
      if (turn === generation) view.listing = { ...page, entries: [...view.listing.entries, ...page.entries], scanned: view.listing.scanned + page.scanned, skipped: view.listing.skipped + page.skipped };
    } catch (cause) { if (turn === generation) { view.message = message(cause); view.changed = true; } }
    finally { if (turn === generation) busy = false; }
  }
  function follow(event: MouseEvent) {
    const link = (event.target as Element).closest<HTMLAnchorElement>('a');
    if (!link) return;
    const url = new URL(link.href);
    if (url.origin !== location.origin) { link.target = '_blank'; link.rel = 'noopener noreferrer'; return; }
    if (link.getAttribute('href')?.startsWith('#file-')) {
      event.preventDefault();
      if (url.hash === '#file-unavailable') view.message = 'This linked file is unavailable or outside the exposed roots.';
      else document.getElementById(decodeURIComponent(url.hash.slice(1)))?.scrollIntoView({ block: 'start' });
    } else {
      const target = fileSelection(url);
      if (target) { event.preventDefault(); navigate(target); }
    }
  }
  onMount(() => { heading?.focus(); return () => { ++generation; }; });
  $effect(() => { const ref = selection; untrack(() => { void choose(ref); }); });
  $effect(() => { const available = online; const observed = observation; untrack(() => { if (!available) { ++generation; busy = false; } else if (observed) { if (view.entry) void inspect(); else if (selection.root && !busy) void load(); } }); });
</script>

<div class="file-pane" role="dialog" aria-modal="true" aria-label="Machine files" tabindex="-1">
  <header><button onclick={close}>{origin ? 'Back to conversation' : 'Back to workspace'}</button><span>Files · {roots?.host ?? 'Host unavailable'}</span><button onclick={disconnect} disabled={!online}>Disconnect</button></header>
  <div class="file-toolbar">
    <label>Exposed root<select aria-label="Exposed root" value={selection.root} onchange={e => navigate({ root: e.currentTarget.value, path: '' })}><option value="">Choose a root</option>{#each roots?.roots ?? [] as exposed}<option value={exposed.id}>{exposed.label} · {exposed.id}</option>{/each}</select></label>
    <button disabled={!online || busy} onclick={() => void (selection.root ? (view.entry ? inspect() : load()) : files.roots().then(r => roots = r).catch(cause => { if (!superseded(cause)) view.message = message(cause); }))}>Refresh observation</button>
  </div>
  <nav aria-label="File breadcrumb">{#if root}<button onclick={() => navigate({ root: root!.id, path: '' })}>{root.label}</button>{#if root.kind === 'directory'}{#each selection.path.split('/').filter(Boolean) as part, index}<span>/</span><button onclick={() => navigate({ root: root!.id, path: selection.path.split('/').slice(0, index + 1).join('/') })}>{part}</button>{/each}{/if}{/if}</nav>
  <h2 bind:this={heading!} tabindex="-1">{view.entry?.name ?? (selection.root ? 'Opening file…' : 'Choose an exposed root')}</h2>
  {#if view.entry}<p class="observation">Live file observed {new Date(view.entry.observed_at).toLocaleString()} · {view.entry.size.toLocaleString()} bytes<br /><span title={view.entry.version}>Version {view.entry.version.slice(0, 16)}</span></p>{/if}
  {#if !online}<p class="file-status" role="status">Offline · showing the last observation. <button onclick={reconnect}>Reconnect</button></p>{/if}
  {#if view.changed}<p class="file-status" role="status">Changed since this observation. <button disabled={!online || busy} onclick={() => void load()}>Load current version</button></p>{/if}
  {#if view.message}<p class="file-status" role="status">{view.message}{#if online && !view.url && view.entry && view.entry.kind !== 'directory'}<button onclick={reconnect}>Reconnect file session</button>{/if}</p>{/if}
  {#if busy}<p class="loading" role="status">Reading exposed files…</p>{/if}
  <div class="file-body" bind:this={body!}>
    {#if view.listing}
      <ul class="entries">{#each view.listing.entries as entry}<li><button disabled={entry.kind === 'unsupported'} onclick={() => navigate(entry.reference)}><span>{entry.name}{entry.kind === 'directory' ? '/' : ''}</span><small>{entry.kind === 'unsupported' ? 'Unsupported entry' : entry.kind}</small></button></li>{/each}</ul>
      <p class="observation">{view.listing.entries.length} entries shown · {view.listing.scanned} examined · {view.listing.skipped} hidden or unavailable entries skipped. Filesystem order.</p>
      {#if view.listing.next}<button disabled={!online || busy || view.changed} onclick={() => void more()}>Load more entries</button>{/if}
      {#if view.changed}<button disabled={!online || busy} onclick={() => void load()}>Restart directory listing</button>{/if}
    {:else if view.entry}
      {#if view.url}<div class="content-actions">{#if online && !view.changed}<a href={`${view.url}&download=true`} download>Download bytes</a>{/if}{#if view.text?.html}<button aria-pressed={source} onclick={() => source = !source}>{source ? 'Show rendered Markdown' : 'Show source'}</button>{/if}</div>{/if}
      {#if view.text}
        {#if view.text.notice}<p class="file-status">{view.text.notice}</p>{/if}
        {#if view.text.html && !source}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events (Delegate native anchor clicks, including keyboard activation, from sanitized Markdown.) -->
          <article class="file-markdown" onclick={follow}>{@html view.text.html}</article>
        {:else}<pre class="source"><code>{#each view.text.source.split('\n') as line, index}<span class="line"><span class="line-number" aria-hidden="true">{index + 1}</span><span>{line || ' '}</span></span>{/each}</code></pre>{/if}
        <p class="observation digest">Read digest SHA-256: {view.text.digest}</p>
      {:else if online && !view.changed && view.url}
        {#if view.entry.kind === 'image'}<img class="preview" src={view.url} alt={view.entry.name} onerror={() => view.message = 'Image display failed. Download bytes or refresh the observation.'} />
        {:else if view.entry.kind === 'video'}<video controls src={view.url} preload="metadata" onerror={() => view.message = 'This video could not be decoded. Download its bytes to use another player.'}><track kind="captions" /></video>
        {:else if view.entry.kind === 'audio'}<audio controls src={view.url} preload="metadata" onerror={() => view.message = 'This audio could not be decoded. Download its bytes to use another player.'}></audio>
        {:else if view.entry.kind === 'pdf'}<a class="pdf" href={view.url} target="_blank" rel="noopener noreferrer">Open PDF</a><p>Open with your browser’s PDF support. Browsers without a PDF viewer may download the file.</p>
        {:else if view.entry.kind === 'download'}<p>This format is available as a byte download.</p>{/if}
      {:else if view.entry.kind === 'unsupported'}<p>This entry type is unsupported and cannot be opened.</p>{/if}
    {/if}
  </div>
</div>
<style>
  .file-pane { position: fixed; inset: 70px 24px 20px; z-index: 40; background: #fffef9; border: 1px solid #ccd6be; border-radius: 12px; box-shadow: 0 0 0 100vmax #27352170; display: flex; flex-direction: column; overflow: hidden; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 14px 20px; border-bottom: 1px solid #dce2d3; font-size: 12px; }
  .file-toolbar { display: flex; align-items: end; gap: 16px; padding: 14px 20px 0; }.file-toolbar label { flex: 1; }select { width: 100%; padding: 9px; border: 1px solid #cbd3bf; border-radius: 6px; color: inherit; background: #fffef9; font: inherit; }
  nav { display: flex; align-items: center; flex-wrap: wrap; padding: 8px 20px; gap: 4px; }nav button { border: 0; padding: 4px; background: none; font-size: 11px; }
  h2 { margin: 4px 20px; font: 25px Georgia, serif; overflow-wrap: anywhere; }.observation { font-size: 10px; color: #76816c; overflow-wrap: anywhere; line-height: 1.6; margin: 8px 20px; }
  .file-body { overflow: auto; flex: 1; min-height: 0; padding: 18px 24px 32px; overscroll-behavior: contain; }.file-body .observation { margin-left: 0; }.file-status, .loading { padding: 9px 16px; margin: 6px 20px; font-size: 12px; background: #f7efd8; }.file-status button { margin-left: 10px; }
  .entries { list-style: none; padding: 0; margin: 0 0 18px; }.entries button { display: flex; width: 100%; gap: 12px; align-items: center; justify-content: space-between; padding: 12px; text-align: left; border: 0; border-bottom: 1px solid #e3e8db; border-radius: 0; }.entries span { overflow-wrap: anywhere; }.entries small { color: #838d77; }
  .content-actions { display: flex; gap: 20px; align-items: center; margin-bottom: 20px; font-size: 12px; }.preview, video { display: block; max-width: 100%; margin: auto; }video { max-height: 65vh; }audio { width: min(100%, 600px); }.pdf { display: inline-block; padding: 16px; border: 1px solid #b7c8a5; border-radius: 6px; }
  .source { margin: 0; overflow: auto; font: 12px/1.7 ui-monospace, monospace; tab-size: 4; }.line { display: flex; min-width: max-content; }.line-number { user-select: none; min-width: 4em; text-align: right; padding-right: 1em; color: #919a87; border-right: 1px solid #e4e8dc; margin-right: 1em; }.file-markdown { line-height: 1.75; overflow-wrap: anywhere; max-width: 1000px; margin: auto; }.file-markdown :global(img) { max-width: 100%; }.file-markdown :global(pre) { overflow: auto; padding: 16px; background: #eef1e7; }.file-markdown :global(table) { display: block; overflow: auto; border-collapse: collapse; }.file-markdown :global(td), .file-markdown :global(th) { padding: 8px; border: 1px solid #d6deca; }.digest { margin-top: 24px; }
  @media (max-width: 650px) { .file-pane { inset: 54px 4px 4px; border-radius: 8px; }header { padding: 10px; gap: 6px; flex-wrap: wrap; }header span { display: block; flex-basis: 100%; order: 1; font-size: 10px; overflow-wrap: anywhere; }.file-toolbar { padding: 10px; gap: 8px; align-items: end; }.file-toolbar button { font-size: 10px; max-width: 100px; }nav { padding: 0 10px; }h2 { margin: 8px 10px; font-size: 21px; }.file-body { padding: 12px; }.observation, .file-status, .loading { margin-left: 10px; margin-right: 10px; }.source { font-size: 11px; }.file-markdown { font-size: 13px; } }
</style>
