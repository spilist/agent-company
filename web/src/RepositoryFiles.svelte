<script lang="ts">
  // Read-only adaptation of the pinned overlord FileDrawer and Preview.
  import { parentDir, parseFileEntries, type FileEntry } from '../../vendor/overlord/web/src/file-drawer';
  // `changes` is overlord's file screen for this host (the server's `files` link, `/f/HOST`), absent when overlord is unconfigured; it lands in overlord, where changes and diff are shown in the pane drawer; ac renders no diff itself.
  let { root, repo, token, changes, onclose }: { root: string; repo: string; token: string; changes?: string; onclose: () => void } = $props();
  let dir = $state(''), search = $state(''), entries = $state<FileEntry[]>([]), error = $state(''), loading = $state(false), truncated = $state(false);
  let path = $state(''), content = $state(''), html = $state(''), image = $state(''), showSource = $state(false);
  let seq = 0, timer: ReturnType<typeof setTimeout> | undefined;
  async function request(name: string, params: Record<string, string>) {
    const query = new URLSearchParams({ repo, ...params });
    const response = await fetch(`${root.replace(/\/$/, '')}/api/${name}?${query}`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(10000) });
    if (!response.ok) throw new Error(`Unable to read files (${response.status}).`);
    return await response.json() as Record<string, unknown>;
  }
  async function loadFiles(next: string, q: string) {
    const current = ++seq; loading = true; error = '';
    try {
      const result = await request('repo-files', { dir: next, q });
      if (seq === current) { dir = String(result.dir ?? ''); entries = parseFileEntries(result.entries); truncated = result.truncated === true; }
    } catch (cause) { if (seq === current) error = cause instanceof Error ? cause.message : String(cause); }
    finally { if (seq === current) loading = false; }
  }
  async function openFile(next: string) {
    clearTimeout(timer); const current = ++seq; path = next; content = ''; html = ''; showSource = false; if (image) URL.revokeObjectURL(image); image = ''; error = ''; loading = true;
    try { const result = await request('repo-file', { path: next }); if (seq === current) { content = String(result.text ?? ''); html = String(result.html ?? ''); if (Array.isArray(result.image)) image = URL.createObjectURL(new Blob([new Uint8Array(result.image as number[])], { type: String(result.mime) })); } }
    catch (cause) { if (seq === current) error = cause instanceof Error ? cause.message : String(cause); }
    finally { if (seq === current) loading = false; }
  }
  function browse(next: string) { clearTimeout(timer); search = ''; void loadFiles(next, ''); }
  function find(value: string) { search = value; clearTimeout(timer); timer = setTimeout(() => void loadFiles(dir, search), 180); }
  $effect(() => { void loadFiles('', ''); return () => { seq++; clearTimeout(timer); if (image) URL.revokeObjectURL(image); }; });
</script>

<div class="file-preview drawer" role="dialog" aria-label="Project files" aria-modal="true" tabindex="-1">
  {#if path}
    <header class="panel-top"><button type="button" onclick={() => { path = ''; browse(dir); }}>← Back</button><span class="file-name">{path}</span>{#if html}<button type="button" onclick={() => showSource = !showSource}>{showSource ? 'Preview' : 'Source'}</button>{/if}<button type="button" aria-label="Close files" onclick={onclose}>✕</button></header>
    <div class="file-body preview">
      {#if loading}<p class="drawer-empty">Loading…</p>{:else if error}<p class="drawer-empty" role="alert">{error}</p>{:else if image}<img src={image} alt={path} />{:else if html && !showSource}<div class="markdown">{@html html}</div>{:else}<pre>{content}</pre>{/if}
    </div>
    {#if changes}<footer><span class="file-name">{path}</span><a class="changes" href={changes}>변경사항 보기</a></footer>{/if}
  {:else}
    <header class="panel-top"><span class="file-name">Files · {repo}</span>{#if changes}<a class="changes" href={changes}>변경사항 보기</a>{/if}<button type="button" aria-label="Refresh files" onclick={() => void loadFiles(dir, search)}>↻</button><button type="button" aria-label="Close files" onclick={onclose}>✕</button></header>
    <div class="search-bar"><input type="search" aria-label="Search files" placeholder="Search files…" value={search} oninput={e => find(e.currentTarget.value)} /></div>
    <div class="file-body drawer-list"><div class="drawer-items">
      {#if !search && dir}<button type="button" class="drawer-row row-main dir-up" onclick={() => browse(parentDir(dir))}><span class="dir-ic">↩</span><span class="row-path">.. ({dir})</span></button>{/if}
      {#if loading}<p class="drawer-empty">Loading…</p>{:else if error}<p class="drawer-empty" role="alert">{error}</p>{:else if entries.length === 0}<p class="drawer-empty">No files found.</p>{:else}
        {#each entries as entry (entry.path)}
          {#if entry.is_dir}<button type="button" class="drawer-row row-main" onclick={() => browse(entry.rel)}><span class="dir-ic">▸</span><span class="row-path">{entry.name}/</span></button>
          {:else}<button type="button" class="drawer-row row-main" class:muted={!entry.previewable} disabled={!entry.previewable} onclick={() => void openFile(entry.path)}><span class="file-ic">·</span><span class="row-path" title={entry.rel}>{search ? entry.rel : entry.name}</span></button>{/if}
        {/each}
      {/if}
    {#if truncated}<p class="drawer-empty">Search results are limited. Search within a folder to see more.</p>{/if}
    </div></div>
  {/if}
</div>

<style>
  @keyframes files-in { from { transform: translateX(100%); } to { transform: none; } }
  @keyframes files-in-phone { from { transform: translateY(100%); } to { transform: none; } }
  .file-preview { position: fixed; inset: var(--workspace-top, 0px) 0 0 auto; z-index: 40; width: var(--width-files); height: calc(100dvh - var(--workspace-top, 0px)); display: flex; flex-direction: column; background: var(--bg); color: var(--fg); font: var(--fs-ui) var(--mono); border-left: 1px solid var(--line-strong); animation: files-in .18s ease-out; }
  header { display: flex; align-items: center; gap: var(--g3); }
  header button { min-height: 44px; min-width: var(--tap); padding: 0 var(--g4); }
  header { padding: var(--g4) var(--g5); border-bottom: 1px solid var(--line); }
  .panel-top { flex: none; }
  .file-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .file-body { flex: 1; min-height: 0; overflow: auto; -webkit-overflow-scrolling: touch; display: flex; }
  .drawer-list { flex-direction: column; padding: var(--g2) 0; }.drawer-items { margin-top: auto; display: flex; flex-direction: column; width: 100%; }
  .drawer-empty { margin: 0; padding: var(--g8) var(--g6); color: var(--dim); }.drawer-row { flex: none; display: flex; align-items: center; min-height: 44px; border-top: 1px solid var(--line); }
  .row-main { width: 100%; gap: var(--g3); padding: var(--g2) var(--g5); text-align: left; color: var(--fg); background: none; font: var(--fs-ui) var(--mono); }.row-main:active { background: var(--row); }.row-main.muted { color: var(--dim); opacity: .55; }
  .row-path { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.dir-ic { flex: none; width: var(--width-file-icon); color: var(--work); }.file-ic { flex: none; width: var(--width-file-icon); color: var(--dim); text-align: center; }.dir-up { color: var(--dim); }
  .search-bar { flex: none; padding: var(--g3) var(--g5); border-bottom: 1px solid var(--line); }.search-bar input { width: 100%; box-sizing: border-box; min-height: var(--tap); padding: var(--g3) var(--g4); border: 1px solid var(--line-strong); background: var(--bg); color: var(--fg); font: 16px var(--mono); }
  footer { flex: none; display: flex; align-items: center; gap: var(--g3); padding: var(--g2) var(--g3) var(--space-safe); border-top: 1px solid var(--line); }
  .changes { display: inline-flex; align-items: center; min-height: 44px; padding: 0 var(--g4); color: var(--fg); font: var(--fs-ui) var(--mono); text-decoration: underline; white-space: nowrap; }
  .preview img { max-width: 100%; max-height: 100%; object-fit: contain; margin: auto; }
  .markdown { padding: var(--g5); overflow-wrap: anywhere; font: var(--fs-read)/1.6 var(--sans); }
  pre { flex: 1; margin: 0; padding: var(--g4) var(--g5); white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; font: var(--fs-ui)/1.5 var(--mono); }
  @media (max-width: 650px) {
    .file-preview { inset: 0; width: 100vw; height: 100dvh; border-left: 0; animation: files-in-phone .18s ease-out; }
  }
</style>
