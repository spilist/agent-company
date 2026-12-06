<script lang="ts">
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import Whiteboard from '../Whiteboard.svelte';
  import ThreadPane from '../ThreadPane.svelte';
  import Composer from '../Composer.svelte';
  import FilePane from '../FilePane.svelte';
  import { FilesClient, fileSelection, type FileRef } from '../files.ts';
  import { actorName, needsAttention, boards, parentTitle, targetKey, threadTitle, type Board, type Depth, type ImageRef, type SavedSubmission, type Target, type Workspace } from '../workspace.ts';

  let data = $state<Workspace | null>(null);
  let token = $state('');
  let connected = $state(false);
  let busy = $state(false);
  let loaded = $state(false);
  let error = $state('');
  let connectionError = $state('');
  let updated = $state('');
  let selected = $state('');
  let target = $state<Target>({ kind: 'main' });
  let depth = $state<Depth>('working');
  let search = $state('');
  let mine = $state(false);
  let pending = $state<SavedSubmission | null>(null);
  let showCompany = $state(false);
  let needsLogin = $state(false);
  let fileLogin = $state(false);
  let fileTarget = $state<FileRef | null>(null);
  let fileOrigin = $state(false);
  let fileStatus = $state('');
  let fileObservation = $state(0);
  let fileFocus: HTMLElement | null = null;
  let observation: AbortController | undefined;
  let refreshing = false;
  let refreshAfterCommit = false;
  let commitEpoch = 0;
  const imageCache = new Map<string, Promise<string>>();
  const imageUrls = new Set<string>();
  const endpoint = `${resolve('/').replace(/\/$/, '')}/api`;
  const files = new FilesClient(endpoint, () => token, message => fileStatus = message);
  const selectedThread = $derived(data?.threads.find(t => t.id === selected));
  const context = $derived(selectedThread ? `thread.${selectedThread.id}` : `board.${targetKey(target)}`);
  const contextTitle = $derived(data ? selectedThread ? threadTitle(data, selectedThread) : parentTitle(data, target) : 'Main');
  const allBoards = $derived(data ? boards(data, target) : []);
  const attentionCount = $derived(data?.threads.filter(t => needsAttention(data!, t)).length ?? 0);
  const visible = $derived(allBoards.map(board => ({ ...board, threads: board.threads.filter(t => {
    if (mine && !needsAttention(data!, t)) return false;
    const query = search.trim().toLowerCase();
    return !query || `${board.title} ${threadTitle(data!, t)} ${data!.comments.filter(c => c.thread === t.id).map(c => c.body).join(' ')}`.toLowerCase().includes(query);
  }) })).filter(b => b.threads.length || (!search && !mine && (b.key === 'main' || b.key === targetKey(target)))));
  const omitted = $derived((data?.threads.length ?? 0) - visible.reduce((n, b) => n + b.threads.length, 0));
  const main = $derived(data?.commissions.find(c => c.role === 'main' && !c.revoked_at));
  const mainObservation = $derived(data?.delivery.connectors.find(c => c.session === main?.session));

  function loadPending(actor: string): SavedSubmission | null {
    try { return JSON.parse(localStorage.getItem(`ac.pending.actor.${actor}`) ?? 'null'); }
    catch { error = 'A saved submission could not be decoded. Its original record is retained.'; return null; }
  }
  async function refresh() {
    if (!token || refreshing) return;
    refreshing = true; refreshAfterCommit = false;
    const observationEpoch = commitEpoch;
    const controller = new AbortController(); observation = controller;
    try {
      const response = await fetch(`${endpoint}/state`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10000)]) });
      if (!response.ok) throw new Error(response.status === 401 ? 'The access key was not accepted.' : `Workspace unavailable (${response.status}).`);
      const snapshot: Workspace = await response.json();
      if (controller.signal.aborted) return;
      if (needsLogin || snapshot.actor !== data?.actor) pending = loadPending(snapshot.actor);
      if (pending?.committed && pending.actor === snapshot.actor && observationEpoch === commitEpoch) { localStorage.removeItem(`ac.pending.actor.${pending.actor}`); pending = null; }
      data = snapshot; connected = true; needsLogin = false; fileLogin = false; ++fileObservation; connectionError = ''; updated = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    } catch (cause) {
      if (controller.signal.aborted) return;
      connected = false; connectionError = cause instanceof Error ? cause.message : String(cause);
    } finally { refreshing = false; if (refreshAfterCommit) void refresh(); }
  }
  async function connect() { error = ''; sessionStorage.setItem('ac.workspace.access', token); await files.reconnect(); await refresh(); }
  async function disconnect() {
    observation?.abort(); connected = false; needsLogin = true; showCompany = false;
    const closing = files.disconnect();
    token = ''; sessionStorage.removeItem('ac.workspace.access');
    await closing;
  }
  function openFile(reference: FileRef) {
    if (!fileTarget) { fileOrigin = !!selectedThread; fileFocus = document.activeElement as HTMLElement; }
    const url = new URL(location.href); url.searchParams.set('file_root', reference.root); url.searchParams.set('file_path', reference.path);
    if (reference.anchor) url.searchParams.set('file_anchor', reference.anchor); else url.searchParams.delete('file_anchor');
    history.pushState({ ...history.state }, '', url); fileTarget = reference;
  }
  function closeFiles(push = true) {
    fileTarget = null;
    if (push) { const url = new URL(location.href); for (const key of ['file_root', 'file_path', 'file_anchor']) url.searchParams.delete(key); history.pushState({ ...history.state }, '', url); }
    requestAnimationFrame(() => fileFocus?.focus({ preventScroll: true }));
  }
  async function send(command: Record<string, unknown>, key: string = crypto.randomUUID()) {
    if (pending || busy || !connected || !data) return false;
    pending = { input: { key, command }, actor: data.actor, draft: ['comment', 'discuss'].includes(String(command.operation)) ? `ac.compose.${context}` : null, previousComment: command.operation === 'comment' ? data.comments.filter(c => c.thread === command.thread && c.actor === 'commander').at(-1)?.id ?? null : null };
    localStorage.setItem(`ac.pending.actor.${data.actor}`, JSON.stringify(pending));
    return await retry();
  }
  async function retry() {
    if (!pending || pending.committed || busy || pending.actor !== data?.actor) return false;
    busy = true; error = '';
    const submission = pending;
    let rejectedCurrent = false;
    const current = () => data?.actor === submission.actor && pending?.actor === submission.actor && pending.input.key === submission.input.key;
    try {
      const response = await fetch(`${endpoint}/commands`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }, body: JSON.stringify(submission.input), signal: AbortSignal.timeout(15000) });
      const result = await response.json();
      if (!response.ok) {
        if ([400, 409, 422].includes(response.status)) { if (loadPending(submission.actor)?.input.key === submission.input.key) localStorage.removeItem(`ac.pending.actor.${submission.actor}`); if (current()) { rejectedCurrent = true; pending = null; await refresh(); } }
        throw new Error(result.error ?? 'The operation was rejected. Read the current conversation before trying again.');
      }
      if (submission.draft) {
        const draft = JSON.parse(localStorage.getItem(submission.draft) ?? '{}');
        if (draft.body === submission.input.command.body && JSON.stringify((draft.images ?? []).map((i: ImageRef) => i.id)) === JSON.stringify(submission.input.command.images ?? [])) localStorage.removeItem(submission.draft);
      }
      if (current() && submission.input.command.operation === 'discuss') selected = result.result.thread;
      submission.committed = true;
      if (loadPending(submission.actor)?.input.key === submission.input.key) localStorage.setItem(`ac.pending.actor.${submission.actor}`, JSON.stringify(submission));
      if (current()) { pending = { ...submission }; ++commitEpoch; refreshAfterCommit = true; await refresh(); }
      return true;
    } catch (cause) { if (current() || (rejectedCurrent && data?.actor === submission.actor)) error = cause instanceof Error ? cause.message : String(cause); return false; }
    finally { busy = false; }
  }
  async function download(id: string, title: string) {
    try {
      const response = await fetch(`${endpoint}/wiki/${encodeURIComponent(id)}`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(10000) });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? 'The verified Markdown is unavailable.');
      const url = URL.createObjectURL(new Blob([result.content], { type: 'text/markdown;charset=utf-8' }));
      const link = document.createElement('a'); link.href = url; link.download = `${title}.md`; link.click(); setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (cause) { error = cause instanceof Error ? cause.message : String(cause); }
  }
  function loadImage(id: string): Promise<string> {
    if (!imageCache.has(id)) imageCache.set(id, (async () => {
      const response = await fetch(`${endpoint}/images/${encodeURIComponent(id)}`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(10000) });
      if (!response.ok) throw new Error('Attached image unavailable');
      const url = URL.createObjectURL(await response.blob()); imageUrls.add(url); return url;
    })().catch(e => { imageCache.delete(id); throw e; }));
    return imageCache.get(id)!;
  }
  async function upload(file: File): Promise<ImageRef> {
    if (file.size > 8 * 1024 * 1024) throw new Error('Use an image smaller than 8 MiB.');
    const response = await fetch(`${endpoint}/images`, { method: 'POST', headers: { Authorization: `Bearer ${token}` }, body: file, signal: AbortSignal.timeout(30000) });
    const result = await response.json();
    if (!response.ok) throw new Error(result.error ?? 'The image could not be preserved.');
    return result;
  }
  function compose(board: Board) { selected = ''; target = board.target; requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')?.focus()); }
  function open(id: string) { selected = id; const thread = data?.threads.find(t => t.id === id); if (thread) target = thread.target; }
  function close() { const old = selected; selected = ''; requestAnimationFrame(() => document.querySelector<HTMLButtonElement>(`[data-thread="${CSS.escape(old)}"] .note-content`)?.focus({ preventScroll: true })); }
  function visit(destination: Target) { target = destination; selected = ''; search = ''; mine = false; requestAnimationFrame(() => document.querySelector(`[data-board="${CSS.escape(targetKey(target))}"]`)?.scrollIntoView({ block: 'center', behavior: 'smooth' })); }
  function focusGoal(id: string) { visit({ kind: 'mission', id }); }
  onMount(() => {
    token = sessionStorage.getItem('ac.workspace.access') ?? '';
    try { const saved = JSON.parse(localStorage.getItem('ac.canvas') ?? '{}'); selected = saved.selected ?? ''; target = saved.target ?? { kind: 'main' }; depth = ['overview', 'working', 'evidence'].includes(saved.depth) ? saved.depth : 'working'; } catch { /* @recovery Disposable view state never changes sources or authority. */ }
    files.restore(); fileTarget = fileSelection(new URL(location.href));
    const pop = () => { const ref = fileSelection(new URL(location.href)); if (ref) fileTarget = ref; else closeFiles(false); };
    window.addEventListener('popstate', pop);
    loaded = true; void refresh();
    const wake = () => { if (!document.hidden) void refresh(); };
    const timer = setInterval(wake, 3000);
    window.addEventListener('online', wake); document.addEventListener('visibilitychange', wake);
    return () => { observation?.abort(); window.removeEventListener('popstate', pop); clearInterval(timer); window.removeEventListener('online', wake); document.removeEventListener('visibilitychange', wake); for (const url of imageUrls) URL.revokeObjectURL(url); };
  });
  $effect(() => { if (loaded) localStorage.setItem('ac.canvas', JSON.stringify({ selected, target, depth })); });
</script>

<svelte:head><title>Company in conversation · AC</title><meta name="description" content="A shared whiteboard for goals, conversations and useful work." /></svelte:head>
<svelte:window onkeydown={e => { if (e.key === 'Escape') { if (fileTarget) closeFiles(); else { close(); showCompany = false; } } }} />
<div class="shell" inert={!!fileTarget}>
  <header class="topbar"><a class="wordmark" href={resolve('/')}>ac<span>company in conversation</span></a><div class="connection"><span class="dot" class:online={connected}></span><span>{connected ? `Updated ${updated}` : data ? 'Disconnected · showing last observation' : 'Your shared workspace'}</span>{#if data}<button aria-label="Company and connection" onclick={() => showCompany = !showCompany}>◌</button>{/if}</div></header>
  {#if needsLogin || !data}
    <main class="welcome"><p class="eyebrow">A PLACE FOR WHAT COMES NEXT</p><h1>Big intentions.<br />One conversation.</h1><p class="welcome-copy">Bring an idea, a problem, or a direction.<br />Work takes shape on a shared whiteboard.</p><form class="connect" onsubmit={e => { e.preventDefault(); void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={token} disabled={!loaded} required /></label><button class="primary" disabled={!loaded}>Connect</button></form></main>
  {/if}
  {#if data}
    <div hidden={needsLogin}>
    <main class="workspace">
      <section class="goals" aria-label="Goals and commitments"><span class="eyebrow">THE BIG PICTURE</span><div class="goal-list">{#if !data.journal.missions.length}<p>Your first goal can start with a message to main.</p>{/if}{#each data.journal.missions as mission (mission.id)}<button onclick={() => focusGoal(mission.id)}><span class="goal-dot"></span>{mission.revisions.at(-1)?.title}<span>↗</span></button>{/each}</div></section>
      <div class="intro"><div><p class="eyebrow">OUR WORK, TAKING SHAPE</p><h1>Room to think. Space to move.</h1></div><p>Every note is a conversation.<br />Open one, or start somewhere new.</p></div>
      <div class="toolbar"><button onclick={() => openFile({ root: '', path: '' })}>Files</button><div class="view-switch" aria-label="Semantic zoom">{#each [['overview','Overview'],['working','Working'],['evidence','Evidence']] as [key,label]}<button class:active={depth === key} aria-pressed={depth === key} onclick={() => { depth = key as Depth; if (key === 'evidence' && !selected && visible.flatMap(b => b.threads)[0]) open(visible.flatMap(b => b.threads)[0].id); }}>{label}</button>{/each}</div><button class="attention-filter" class:active={mine} aria-pressed={mine} onclick={() => mine = !mine}>Needs me <span>{attentionCount}</span></button><label class="search"><span>⌕</span><input aria-label="Find a conversation" placeholder="Find a conversation" bind:value={search} /></label></div>
      {#if mine || search}<p class="scope">Showing {data.threads.length - omitted} of {data.threads.length} conversations · {omitted} hidden by this view. <button onclick={() => { mine = false; search = ''; }}>Show everything</button></p>{/if}
      {#if !main?.session}<p class="main-wait">Main has no active receiver. Your message stays on the board until an owner connects.</p>{/if}
      <div class="canvas" aria-label="Parent whiteboards">{#each visible as board (board.key)}<Whiteboard {data} {board} {depth} {selected} {open} {compose} {connected} {pending} {busy} />{/each}{#if !visible.length}<p class="empty-search">No conversations match this view. Hidden work has not been resolved.</p>{/if}</div>
      <div class="canvas-note"><span>Shared intent. Visible responsibility.</span><span>Drag a note's handle to arrange your working view.</span></div>
    </main>
    {#if selectedThread}{#key selectedThread.id}<ThreadPane {data} {connected} {pending} {busy} thread={selectedThread} {send} disabled={busy || !!pending || !connected} {download} {loadImage} {close} {open} {visit} {files} {openFile} />{/key}{/if}
    <div class="composer-dock">{#key context}<Composer {context} title={contextTitle} target={selectedThread?.target ?? target} thread={selectedThread?.id ?? null} {send} disabled={busy || !!pending || !connected} {upload} newConversation={() => { if (selectedThread) target = selectedThread.target; selected = ''; }} />{/key}</div>
    {#if showCompany}<aside class="company-panel" aria-label="Company and connection"><button class="panel-close" aria-label="Close company information" onclick={() => showCompany = false}>×</button><h2>People & responsibility</h2><p class="muted">Connected as {actorName(data, data.actor)}</p><h3>Main</h3><p>{main?.session ? actorName(data, main.session) : 'No active owner'}</p>{#if main}<p class="muted">{main.reason}</p><p class="muted">Binding {main.generation} · {main.sessions.length} enrolled sessions</p>{/if}{#if mainObservation}<p class="muted">Last observed {mainObservation.availability} at {new Date(mainObservation.observed_at).toLocaleString()}. This observation does not prove current availability.</p>{/if}<details><summary>Registered sessions</summary>{#each data.sessions as session}<p>{session.label} · {session.engine}</p><p class="muted"><code>{session.provider_session}</code></p>{/each}</details><details><summary>Standing and direct authority</summary>{#each data.commissions as c}<p>{c.role} · {c.revoked_at ? 'revoked' : 'active'} · {c.capabilities.join(', ')}</p><p class="muted">{c.reason}</p>{/each}{#each data.grants as grant}<p>{actorName(data, grant.session)} · {grant.revoked_at ? 'revoked' : 'direct grant'}</p><p class="muted">{grant.reason}</p>{/each}</details><button onclick={disconnect}>Disconnect</button></aside>{/if}
    </div>
  {/if}
  {#if error || connectionError || pending}<div class="notice" role="status">{#if pending}<p>{pending.committed ? 'Message saved; waiting for the workspace to update.' : 'A message has no confirmed receipt. Your original input is saved.'}</p>{#if !pending.committed}<button disabled={busy || !connected} onclick={() => void retry()}>Retry saved submission</button>{/if}{:else}<p>{error || connectionError}</p>{/if}{#if data && !connected}<button onclick={() => void refresh()}>Reconnect</button>{/if}{#if error && !pending}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}</div>{/if}
</div>
{#if fileTarget}<FilePane {files} selection={fileTarget} online={connected} observation={fileObservation} origin={fileOrigin} navigate={openFile} close={closeFiles} disconnect={() => void disconnect()} reconnect={() => { if (token) void files.reconnect().then(refresh); else fileLogin = true; }} />{/if}
{#if fileLogin}<form class="file-login" onsubmit={e => { e.preventDefault(); void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={token} required /></label><button>Reconnect</button><button type="button" onclick={() => fileLogin = false}>Cancel</button>{#if connectionError}<p>{connectionError}</p>{/if}</form>{/if}
{#if fileStatus}<div class="file-session-status" role="status">{fileStatus}</div>{/if}

<style>
  :global(*) { box-sizing: border-box; }:global(body) { margin: 0; background: #f2f3eb; color: #3e4b35; font-family: ui-sans-serif, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif; }:global(button), :global(input), :global(textarea) { font: inherit; }:global(button) { cursor: pointer; color: #4c6341; background: #fffef7; border: 1px solid #cbd3bf; padding: 9px 13px; border-radius: 6px; }:global(button:hover) { background: #e9efdf; }:global(button:disabled) { opacity: .45; cursor: default; }:global(input), :global(textarea) { width: 100%; min-width: 0; color: #3f5035; background: #fffef9; border: 1px solid #d7ddcb; border-radius: 6px; padding: 10px 12px; }:global(label) { display: grid; gap: 8px; font-size: 11px; }:global(a) { color: #4f7244; text-underline-offset: 3px; }:global(:focus-visible) { outline: 2px solid #809a65; outline-offset: 3px; }:global(.prose) { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.7; }:global(.muted) { color: #87907b; font-size: 11px; line-height: 1.65; }:global(.primary) { background: #4e6c40; color: #fff; border: 0; }:global(code) { overflow-wrap: anywhere; }
  .file-login { position: fixed; z-index: 70; top: 30%; left: 50%; transform: translateX(-50%); width: min(360px, calc(100vw - 32px)); padding: 24px; border: 1px solid #cbd3bf; border-radius: 8px; background: #fffef9; box-shadow: 0 0 0 100vmax #27352170; }.file-login button { margin-top: 12px; }
  .file-session-status { position: fixed; bottom: 8px; left: 8px; right: 8px; padding: 12px; z-index: 60; background: #fff1d2; border: 1px solid #c7a65f; font-size: 12px; }
  .topbar { height: 64px; padding: 0 32px; display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid #dce1d1; background: #fafbf4ee; position: sticky; top: 0; z-index: 25; }.wordmark { display: flex; align-items: center; gap: 17px; font: italic 35px Georgia, serif; letter-spacing: -.07em; text-decoration: none; color: #48613b; }.wordmark span { font: 10px ui-sans-serif, sans-serif; letter-spacing: .09em; color: #89947d; }.connection { display: flex; align-items: center; gap: 8px; color: #909a83; font-size: 9px; }.connection button { background: none; border: 0; font-size: 25px; padding: 5px; margin-left: 8px; }.dot { width: 5px; height: 5px; background: #b79e62; border-radius: 50%; }.dot.online { background: #87a16d; }
  .workspace { padding: 0 32px 185px; }.goals { min-height: 78px; padding: 17px 0; display: flex; gap: 26px; align-items: center; border-bottom: 1px solid #dce1d1; }.eyebrow { font-size: 8px; letter-spacing: .16em; color: #8b977e; font-weight: 650; white-space: nowrap; }.goal-list { display: flex; gap: 12px; overflow-x: auto; align-items: center; min-width: 0; padding: 3px; }.goal-list > p { color: #99a38c; font-size: 11px; }.goal-list button { display: flex; align-items: center; gap: 8px; font-size: 10px; white-space: nowrap; padding: 8px 11px; background: #f8faef; border-color: #d9e0cb; }.goal-list button > span:last-child { color: #a0ad90; margin-left: 12px; }.goal-dot { width: 5px; height: 5px; border: 1px solid #879e70; border-radius: 50%; }
  .intro { display: flex; align-items: end; justify-content: space-between; gap: 20px; margin: 32px 0 25px; }.intro h1 { font: 31px/1.3 Georgia, serif; margin: 10px 0 0; color: #47553c; letter-spacing: -.025em; }.intro > p { color: #9aa38c; font-size: 10px; line-height: 1.8; margin: 0; }.toolbar { display: flex; gap: 16px; align-items: center; padding-bottom: 20px; }.view-switch { display: flex; padding: 3px; border: 1px solid #d5ddc7; background: #e9eddc; border-radius: 7px; }.view-switch button { border: 0; background: transparent; color: #8d987e; font-size: 10px; padding: 7px 13px; }.view-switch button.active { color: #4f6642; background: #fffef6; box-shadow: 0 1px 3px #4f633315; }.attention-filter { display: flex; gap: 12px; border: 0; background: none; color: #919c80; font-size: 10px; }.attention-filter span { border-radius: 9px; background: #e3e9d5; min-width: 19px; padding: 1px 5px; font-size: 9px; }.attention-filter.active { background: #f5e7c5; color: #876733; }.search { margin-left: auto; display: flex; align-items: center; gap: 8px; font-size: 22px; color: #a3ad94; }.search input { width: 170px; font-size: 10px; background: transparent; border: 0; padding: 6px; }.scope { font-size: 10px; color: #909b80; margin-top: -7px; }.scope button { font-size: 10px; padding: 3px 7px; background: none; border: 0; text-decoration: underline; }.main-wait { font-size: 10px; color: #9b865c; background: #f4eedc; padding: 10px 13px; border-radius: 5px; margin: 0 0 20px; }
  .canvas { display: flex; flex-wrap: wrap; align-items: start; gap: 24px; padding: 8px 0 26px; min-height: 360px; background-image: radial-gradient(#c9d1bc 0.7px, transparent 0.7px); background-size: 18px 18px; background-position: 7px 6px; }.canvas-note { display: flex; justify-content: space-between; color: #a0aa92; font-size: 8px; margin-top: 15px; }.empty-search { font-size: 12px; color: #8a967b; padding: 30px; }.composer-dock { position: fixed; bottom: 16px; left: 0; right: 0; display: flex; justify-content: center; z-index: 30; pointer-events: none; }.composer-dock :global(form) { pointer-events: auto; }
  .welcome { max-width: 710px; margin: 80px auto; padding: 0 30px; }.welcome h1 { font: 64px/1.15 Georgia, serif; color: #536348; letter-spacing: -.04em; margin: 24px 0; }.welcome-copy { color: #99a38b; line-height: 1.9; font-size: 14px; }.connect { display: flex; gap: 12px; align-items: end; max-width: 430px; margin-top: 38px; }.connect label { flex: 1; }.connect button { height: 40px; padding: 0 22px; }
  .company-panel { position: fixed; right: 18px; top: 76px; width: 350px; max-width: calc(100vw - 36px); max-height: calc(100vh - 240px); overflow: auto; z-index: 26; border: 1px solid #cbd5be; border-radius: 9px; background: #fffff8; box-shadow: 0 8px 30px #3f503322; padding: 24px; } .company-panel h2 { font: 23px Georgia, serif; margin-top: 0; }.company-panel h3 { font-size: 12px; margin-top: 22px; }.company-panel > p { font-size: 12px; }.company-panel details { overflow-wrap: anywhere; font-size: 10px; margin: 22px 0; }.company-panel summary { cursor: pointer; }.panel-close { float: right; border: 0; padding: 0 4px; background: none; font-size: 20px; }
  .notice { position: fixed; bottom: 153px; left: 50%; transform: translateX(-50%); width: min(720px, calc(100vw - 32px)); z-index: 35; padding: 12px 16px; background: #fff1d2; border: 1px solid #d2ba82; border-radius: 8px; display: flex; align-items: center; justify-content: space-between; gap: 10px; font-size: 11px; box-shadow: 0 4px 16px #5f51251a; }.notice p { margin: 0; overflow-wrap: anywhere; }.notice button { font-size: 10px; flex-shrink: 0; }
  @media (max-width: 650px) { .topbar { height: 50px; padding: 0 16px; }.wordmark { font-size: 29px; gap: 10px; }.wordmark span { font-size: 8px; letter-spacing: .02em; }.connection { font-size: 8px; gap: 5px; }.connection button { margin-left: 0; padding: 3px; font-size: 22px; }.workspace { padding: 0 16px 185px; }.goals { display: block; padding: 13px 0; }.goal-list { margin-top: 6px; }.goal-list > p { font-size: 10px; margin: 0; }.intro { margin: 22px 0; }.intro h1 { font-size: 25px; }.intro > p { display: none; }.toolbar { flex-wrap: wrap; gap: 10px; padding-bottom: 12px; }.view-switch button { padding: 7px 10px; font-size: 9px; }.attention-filter { padding: 6px; gap: 6px; font-size: 9px; }.search { width: 100%; margin: 0; font-size: 20px; border-bottom: 1px solid #dce2ce; }.search input { width: 100%; padding: 9px; }.canvas { gap: 20px; }.canvas-note span:last-child { display: none; }.composer-dock { bottom: 8px; }.notice { bottom: 165px; flex-wrap: wrap; }.welcome { margin: 65px auto; }.welcome h1 { font-size: 48px; }.connect { flex-wrap: wrap; }.connection > span:nth-child(2) { max-width: 115px; text-overflow: ellipsis; overflow: hidden; white-space: nowrap; } }
</style>
