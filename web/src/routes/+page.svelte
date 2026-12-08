<script lang="ts">
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import Whiteboard from '../Whiteboard.svelte';
  import Conditions from '../Conditions.svelte';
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
  let rejected = false;
  let fileTarget = $state<FileRef | null>(null);
  let fileOrigin = $state(false);
  let fileStatus = $state('');
  let fileObservation = $state(0);
  let fileFocus: HTMLElement | null = null;
  let observation: AbortController | undefined;
  let dock = $state<HTMLElement>();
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
  const goals = $derived.by(() => { const missions = data?.journal.missions ?? []; const tasks = data?.journal.tasks ?? []; const closed = missions.filter(m => { const own = tasks.filter(t => t.mission === m.id); return own.length > 0 && own.every(t => t.state.phase === 'accepted' || t.state.phase === 'cancelled'); }); return { open: missions.filter(m => !closed.includes(m)), closed }; });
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
      if (response.status === 401) { rejected = true; token = ''; sessionStorage.removeItem('ac.workspace.access'); }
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
    if (rejected) { rejected = false; if (!await identify() && !token) needsLogin = true; }
  }
  async function identify(): Promise<boolean> {
    try {
      const response = await fetch(`${endpoint}/identity`, { signal: AbortSignal.timeout(5000) });
      const offered = response.ok ? (await response.json()).credential : '';
      if (typeof offered !== 'string' || !offered || token) return false;
      token = offered; await connect(); return connected;
    } catch { return false; /* @recovery Without a recognized tailnet identity the access key form remains. */ }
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
    loaded = true; void (token ? refresh() : identify());
    const wake = () => { if (!document.hidden) void refresh(); };
    const timer = setInterval(wake, 3000);
    window.addEventListener('online', wake); document.addEventListener('visibilitychange', wake);
    return () => { observation?.abort(); window.removeEventListener('popstate', pop); clearInterval(timer); window.removeEventListener('online', wake); document.removeEventListener('visibilitychange', wake); for (const url of imageUrls) URL.revokeObjectURL(url); };
  });
  $effect(() => { if (loaded) localStorage.setItem('ac.canvas', JSON.stringify({ selected, target, depth })); });
  $effect(() => {
    const element = dock; if (!element) return;
    const update = () => document.documentElement.style.setProperty('--workspace-dock', `${element.offsetHeight}px`);
    const observer = new ResizeObserver(update); observer.observe(element); update();
    return () => { observer.disconnect(); document.documentElement.style.removeProperty('--workspace-dock'); };
  });

</script>

<svelte:head><title>Company in conversation · AC</title><meta name="description" content="A shared whiteboard for goals, conversations and useful work." /></svelte:head>
{#snippet statusNotice()}<div class="notice" role="status">{#if pending}<p>{pending.committed ? 'Message saved; waiting for the workspace to update.' : 'A message has no confirmed receipt. Your original input is saved.'}</p>{#if !pending.committed}<button disabled={busy || !connected} onclick={() => void retry()}>Retry saved submission</button>{/if}{:else}<p>{error || connectionError}</p>{/if}{#if data && !connected}<button onclick={() => void refresh()}>Reconnect</button>{/if}{#if error && !pending}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}</div>{/snippet}
<svelte:window onkeydown={e => { if (e.key === 'Escape') { if (fileTarget) closeFiles(); else { close(); showCompany = false; } } }} />
<div class="shell" inert={!!fileTarget}>
  <header class="topbar"><a class="wordmark" href={resolve('/')}>Agent Company</a><div class="connection"><span class="dot" class:online={connected}></span><span>{connected ? `Updated ${updated}` : data ? 'Disconnected · showing last observation' : 'Your shared workspace'}</span>{#if data}<button aria-label="Company and connection" onclick={() => showCompany = !showCompany}>◌</button>{/if}</div></header>
  {#if needsLogin || !data}
    <main class="welcome"><h1>Connect to the workspace</h1><p class="welcome-copy">Enter your access key to open the shared workspace.</p><form class="connect" onsubmit={e => { e.preventDefault(); void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={token} disabled={!loaded} required /></label><button class="primary" disabled={!loaded}>Connect</button></form></main>
  {/if}
  {#if data}
    <div hidden={needsLogin}>
    <main class="workspace">
      <section class="goals" aria-label="Goals and commitments"><strong>Goals</strong><div class="goal-list">{#if !data.journal.missions.length}<p>Your first goal can start with a message to main.</p>{:else if !goals.open.length}<p>No goal has unfinished work.</p>{/if}{#each goals.open as mission (mission.id)}<button onclick={() => focusGoal(mission.id)}>{mission.revisions.at(-1)?.title}<span>↗</span></button>{/each}{#if goals.closed.length}<details class="goals-closed"><summary>{goals.closed.length} finished or cancelled</summary>{#each goals.closed as mission (mission.id)}<button onclick={() => focusGoal(mission.id)}>{mission.revisions.at(-1)?.title}<span>↗</span></button>{/each}</details>{/if}</div></section>
      <Conditions {data} />
      <h1 class="workspace-title">Conversations</h1>
      <div class="toolbar"><button onclick={() => openFile({ root: '', path: '' })}>Files</button><div class="view-switch" aria-label="Semantic zoom">{#each [['overview','Overview'],['working','Working'],['evidence','Evidence']] as [key,label]}<button class:active={depth === key} aria-pressed={depth === key} onclick={() => { depth = key as Depth; if (key === 'evidence' && !selected && visible.flatMap(b => b.threads)[0]) open(visible.flatMap(b => b.threads)[0].id); }}>{label}</button>{/each}</div><button class="attention-filter" class:active={mine} aria-pressed={mine} onclick={() => mine = !mine}>Needs me <span>{attentionCount}</span></button><label class="search"><span>⌕</span><input aria-label="Find a conversation" placeholder="Find a conversation" bind:value={search} /></label></div>
      {#if mine || search}<p class="scope">Showing {data.threads.length - omitted} of {data.threads.length} conversations · {omitted} hidden by this view. <button onclick={() => { mine = false; search = ''; }}>Show everything</button></p>{/if}
      {#if !main?.session}<p class="main-wait">Main has no active receiver. Your message stays on the board until an owner connects.</p>{/if}
      <div class="canvas" aria-label="Parent whiteboards">{#each visible as board (board.key)}<Whiteboard {data} {board} {depth} {selected} {open} {compose} {connected} {pending} {busy} />{/each}{#if !visible.length}<p class="empty-search">No conversations match this view. Hidden work has not been resolved.</p>{/if}</div>

    </main>
    {#if selectedThread}{#key selectedThread.id}<ThreadPane {data} {connected} {pending} {busy} thread={selectedThread} {send} disabled={busy || !!pending || !connected} {download} {loadImage} {close} {open} {visit} {files} {openFile} />{/key}{/if}
    <div class="composer-dock" bind:this={dock}>{#if !needsLogin && (error || connectionError || pending)}{@render statusNotice()}{/if}{#key context}<Composer {context} title={contextTitle} target={selectedThread?.target ?? target} thread={selectedThread?.id ?? null} {send} disabled={busy || !!pending || !connected} {upload} newConversation={() => { if (selectedThread) target = selectedThread.target; selected = ''; }} />{/key}</div>
    {#if showCompany}<aside class="company-panel" aria-label="Company and connection"><button class="panel-close" aria-label="Close company information" onclick={() => showCompany = false}>×</button><h2>People & responsibility</h2><p class="muted">Connected as {actorName(data, data.actor)}</p><h3>Main</h3><p>{main?.session ? actorName(data, main.session) : 'No active owner'}</p>{#if main}<p class="muted">{main.reason}</p><p class="muted">Binding {main.generation} · {main.sessions.length} enrolled sessions</p>{/if}{#if mainObservation}<p class="muted">Last observed {mainObservation.availability} at {new Date(mainObservation.observed_at).toLocaleString()}. This observation does not prove current availability.</p>{/if}<details><summary>Registered sessions</summary>{#each data.sessions as session}<p>{session.label} · {session.engine}</p><p class="muted"><code>{session.provider_session}</code></p>{/each}</details><details><summary>Standing and direct authority</summary>{#each data.commissions as c}<p>{c.role} · {c.revoked_at ? 'revoked' : 'active'} · {c.capabilities.join(', ')}</p><p class="muted">{c.reason}</p>{/each}{#each data.grants as grant}<p>{actorName(data, grant.session)} · {grant.revoked_at ? 'revoked' : 'direct grant'}</p><p class="muted">{grant.reason}</p>{/each}</details><button onclick={disconnect}>Disconnect</button></aside>{/if}
    </div>
  {/if}
  {#if (!data || needsLogin) && (error || connectionError || pending)}<div class="detached-notice">{@render statusNotice()}</div>{/if}
</div>
{#if fileTarget}<FilePane {files} selection={fileTarget} online={connected} observation={fileObservation} origin={fileOrigin} navigate={openFile} close={closeFiles} disconnect={() => void disconnect()} reconnect={() => { if (token) void files.reconnect().then(refresh); else void identify().then(known => { if (!known) fileLogin = true; }); }} />{/if}
{#if fileLogin}<form class="file-login" onsubmit={e => { e.preventDefault(); void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={token} required /></label><button>Reconnect</button><button type="button" onclick={() => fileLogin = false}>Cancel</button>{#if connectionError}<p>{connectionError}</p>{/if}</form>{/if}
{#if fileStatus}<div class="file-session-status" role="status">{fileStatus}</div>{/if}

<style>
  :global(*) { box-sizing: border-box; }
  :global(body) { margin: 0; font: 15px/1.6 system-ui, sans-serif; color: #1c1c1c; background: #fff; }
  :global(button), :global(input), :global(textarea), :global(select) { font: inherit; }
  :global(button) { cursor: pointer; color: #1c1c1c; background: #fff; border: 1px solid #bbb; padding: 4px 12px; border-radius: 6px; }
  :global(button:hover) { background: #f6f6f6; }
  :global(button:disabled) { opacity: .5; cursor: default; }
  :global(input), :global(textarea), :global(select) { width: 100%; min-width: 0; color: #1c1c1c; background: #fff; border: 1px solid #bbb; border-radius: 6px; padding: 7px 9px; }
  :global(label) { display: grid; gap: 4px; font-size: 13px; }
  :global(a) { color: #1a4fa0; }
  :global(:focus-visible) { outline: 2px solid #1a4fa0; outline-offset: 2px; }
  :global(.prose) { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.6; }
  :global(.muted) { color: #666; font-size: 12px; line-height: 1.5; }
  :global(.primary) { background: #1c1c1c; color: #fff; border-color: #1c1c1c; }
  :global(code) { overflow-wrap: anywhere; }
  .topbar { height: 48px; padding: 0 12px; display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid #ddd; background: #fff; position: sticky; top: 0; z-index: 25; }
  .wordmark { font-size: 17px; font-weight: 700; text-decoration: none; color: #1c1c1c; }
  .connection { display: flex; align-items: center; gap: 6px; color: #555; font-size: 13px; }.connection button { border: 0; background: none; font-size: 18px; padding: 4px 8px; }.dot { width: 7px; height: 7px; background: #b45309; border-radius: 50%; }.dot.online { background: #555; }
  .workspace { padding: 12px 16px calc(var(--workspace-dock, 130px) + 36px); }.workspace-title { margin: 22px 0 4px; font-size: 18px; }.goals { display: flex; gap: 12px; align-items: baseline; padding: 4px 0 10px; border-bottom: 1px solid #eee; }.goals strong { font-size: 18px; }.goal-list { display: flex; flex-wrap: wrap; gap: 4px 12px; min-width: 0; }.goal-list p { margin: 0; font-size: 13px; color: #666; }.goal-list button { border: 0; background: none; color: #1a4fa0; padding: 2px 0; font-size: 13px; text-align: left; }.goal-list button span { margin-left: 4px; }.goals-closed { font-size: 13px; color: #666; }.goals-closed summary { cursor: pointer; padding: 2px 0; }.goals-closed button { display: block; }
  .toolbar { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; padding: 6px 0; border-bottom: 1px solid #eee; }.toolbar { position: sticky; top: 48px; z-index: 7; background: #fff; }.toolbar button { font-size: 13px; min-height: 34px; }.view-switch { display: flex; }.view-switch button { border: 0; border-radius: 0; border-bottom: 3px solid transparent; background: none; padding: 0 14px; min-height: 40px; font-size: 14px; color: #666; }.view-switch button.active { color: #1c1c1c; font-weight: 700; border-bottom-color: #1c1c1c; }.attention-filter.active { background: #1c1c1c; color: #fff; }.attention-filter span { margin-left: 4px; }.search { margin-left: auto; display: flex; align-items: center; gap: 5px; color: #666; }.search input { width: 190px; font-size: 13px; padding: 2px 6px; min-height: 30px; border-color: #ccc; border-radius: 5px; }.scope, .main-wait { margin: 8px 0; font-size: 12px; color: #666; }.scope button { border: 0; background: none; color: #1a4fa0; padding: 0; text-decoration: underline; }.main-wait { padding: 6px 8px; border-left: 3px solid #b45309; background: #fdf3e3; color: #7a4a00; }
  .canvas { display: flex; flex-wrap: wrap; align-items: start; gap: 16px; padding: 12px 0; min-height: 200px; }.empty-search { font-size: 13px; color: #666; }.composer-dock { position: fixed; bottom: 0; left: 0; right: 0; display: grid; justify-items: center; max-height: min(220px, 32dvh); overflow-y: auto; overscroll-behavior: contain; z-index: 30; background: #fff; border-top: 1px solid #ddd; box-shadow: 0 -2px 8px #0000000f; }
  .welcome { max-width: 880px; margin: 36px auto; padding: 0 16px; }.welcome h1 { font-size: 22px; margin: 6px 0; }.welcome-copy { color: #666; font-size: 13px; }.connect { display: flex; gap: 8px; align-items: end; max-width: 430px; margin-top: 20px; }.connect label { flex: 1; }
  .company-panel { position: fixed; right: 12px; top: 56px; width: 350px; max-width: calc(100vw - 24px); max-height: calc(100dvh - var(--workspace-dock, 130px) - 70px); overflow: auto; z-index: 26; border: 1px solid #bbb; border-radius: 6px; background: #fff; box-shadow: 0 4px 18px #0002; padding: 12px 16px; }.company-panel h2 { font-size: 17px; margin: 0; }.company-panel h3 { font-size: 14px; margin: 14px 0 4px; }.company-panel p, .company-panel details { font-size: 13px; overflow-wrap: anywhere; }.company-panel summary { cursor: pointer; }.panel-close { float: right; border: 0; padding: 0 4px; background: none; font-size: 18px; }
  .notice { width: 100%; padding: 6px 10px; background: #fdf3e3; color: #7a4a00; border: 1px solid #dfc79e; display: flex; align-items: center; justify-content: space-between; gap: 8px; font-size: 13px; }.notice p { margin: 0; overflow-wrap: anywhere; }.notice button { font-size: 12px; flex-shrink: 0; }
  .detached-notice { position: fixed; bottom: 8px; left: 12px; right: 12px; z-index: 35; }
  .file-login { position: fixed; z-index: 70; top: 30%; left: 50%; transform: translateX(-50%); width: min(360px, calc(100vw - 24px)); padding: 16px; border: 1px solid #bbb; border-radius: 6px; background: #fff; box-shadow: 0 0 0 100vmax #0006; }.file-login button { margin-top: 8px; }.file-session-status { position: fixed; bottom: 8px; left: 8px; right: 8px; padding: 8px; z-index: 60; background: #fdf3e3; border: 1px solid #dfc79e; font-size: 13px; }
  @media (max-width: 650px) { .topbar { padding: 4px 12px; }.workspace { padding: 8px 12px calc(var(--workspace-dock, 130px) + 24px); }.goals { display: block; }.goal-list { margin-top: 4px; }.toolbar { gap: 5px; }.search { width: 100%; margin: 4px 0 0; }.search input { width: 100%; font-size: 16px; }.canvas { gap: 12px; }.notice { flex-wrap: wrap; }.connect { flex-wrap: wrap; }.connection > span:nth-child(2) { max-width: 150px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } }
</style>
