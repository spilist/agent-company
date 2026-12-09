<script lang="ts">
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import Whiteboard from '../Whiteboard.svelte';
  import Conditions from '../Conditions.svelte';
  import Goals from '../Goals.svelte';
  import ThreadPane from '../ThreadPane.svelte';
  import { actorName, boards, parentTitle, targetKey, threadTitle, pressed, type Board, type Depth, type Draft, type ImageRef, type Outbox, type SavedSubmission, type Target, type Workspace } from '../workspace.ts';

  let data = $state<Workspace | null>(null);
  let token = $state('');
  let connected = $state(false);
  let busy = $state(false);
  let loaded = $state(false);
  let error = $state('');
  let connectionError = $state('');
  let updated = $state('');
  let tag = '';
  let selected = $state('');
  let target = $state<Target>({ kind: 'main' });
  let depth = $state<Depth>('working');
  let search = $state('');
  let mine = $state(false);
  let pending = $state<SavedSubmission | null>(null);
  let written = $state<Draft[]>([]);
  let draftEpoch = 0;
  const holds = new Set<() => Promise<boolean>>();
  const settling = new Set<Promise<boolean>>();
  let reason = '';
  // A change of what is written that is still on its way; a send waits for it, so a quick send leaves nothing behind.
  function settle(change: () => Promise<boolean>) { reason = ''; const work = change(); settling.add(work); void work.finally(() => settling.delete(work)); return work; }
  let sending = $state(false);
  let alone = false;
  let refused = false;
  let landing = $state<string[] | null>(null);
  let lost = $state(false);
  let showCompany = $state(false);
  let needsLogin = $state(false);
  let rejected = false;
  let observation: AbortController | undefined;
  let top = $state<HTMLElement>();
  let refreshing = false;
  let refreshAfterCommit = false;
  let commitEpoch = 0;
  const imageCache = new Map<string, Promise<string>>();
  const imageUrls = new Set<string>();
  const root = resolve('/');
  const endpoint = `${root.replace(/\/$/, '')}/api`;
  const selectedThread = $derived(data?.threads.find(t => t.id === selected));
  const place = $derived(selectedThread ? [targetKey(selectedThread.target), selectedThread.id] : target.kind === 'main' ? [] : [targetKey(target)]);
  const address = $derived(root + place.map(part => encodeURIComponent(part).replaceAll('%3A', ':')).join('/'));
  const blocked = $derived(busy || !!(pending && !pending.committed) || !connected);
  const outbox: Outbox = {
    get items() { return written; }, get locked() { return pending && !pending.committed ? pending.input.key : null; }, get sending() { return sending; }, get online() { return !blocked; }, get reason() { return reason; },
    write: (command, id = crypto.randomUUID()) => settle(async () => { const kept = await draft(id, 0, command); if (kept) written = [...written.filter(w => w.id !== id), kept]; return !!kept; }),
    revise: (id, body) => settle(async () => {
      const item = written.find(w => w.id === id);
      if (!item || outbox.locked === id) return false;
      const kept = item.command.body === body ? item : await draft(id, item.revision, { ...$state.snapshot(item.command), body });
      if (kept) written = written.map(w => w.id === id ? kept : w);
      return !!kept;
    }),
    remove: id => settle(async () => {
      const item = written.find(w => w.id === id);
      if (!item || outbox.locked === id || !await draft(id, item.revision)) return false;
      written = written.filter(w => w.id !== id); return true;
    }),
    hold(save) { holds.add(save); return () => { holds.delete(save); }; },
    sendAll,
  };
  const allBoards = $derived(data ? boards(data, target) : []);
  const attentionCount = $derived(data?.threads.filter(t => t.status.needs_me).length ?? 0);
  const visible = $derived(allBoards.map(board => ({ ...board, threads: board.threads.filter(t => {
    if (mine && !t.status.needs_me) return false;
    const query = search.trim().toLowerCase();
    return !query || `${board.title} ${threadTitle(data!, t)} ${data!.comments.filter(c => c.thread === t.id).map(c => c.body).join(' ')}`.toLowerCase().includes(query);
  }) })).filter(b => b.threads.length || (!search && !mine && (b.key === 'main' || b.key === targetKey(target)))));
  const omitted = $derived((data?.threads.length ?? 0) - visible.reduce((n, b) => n + b.threads.length, 0));
  const main = $derived(data?.commissions.find(c => c.role === 'main' && !c.revoked_at));

  function loadPending(actor: string): SavedSubmission | null {
    try { return JSON.parse(localStorage.getItem(`ac.pending.actor.${actor}`) ?? 'null'); }
    catch { error = 'A saved submission could not be decoded. Its original record is retained.'; return null; }
  }
  // Keeps a draft with the workspace, or removes it when no command is given; a refusal leaves its reason for the input that asked and the current drafts are read again.
  async function draft(id: string, revision: number, command?: Draft['command']): Promise<Draft | null> {
    try {
      const response = await fetch(`${endpoint}/drafts/${id}${command ? '' : `?revision=${revision}`}`, { method: command ? 'PUT' : 'DELETE', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }, body: command && JSON.stringify({ revision, command }), signal: AbortSignal.timeout(15000) });
      const result = await response.json();
      ++draftEpoch;
      if (response.ok) return result;
      reason = result.error ?? 'The workspace refused it.'; void refresh();
    } catch (cause) { reason = `The workspace could not be reached: ${cause instanceof Error ? cause.message : String(cause)}`; }
    return null;
  }
  // One send for everything written, in the order written, after every open edit is saved; an edit that cannot be saved stops the send, and its input says so. A refused message stays written and the rest still leave.
  async function sendAll() {
    if (sending) return;
    sending = true;
    try {
      for (const save of holds) if (!await save()) return;
      await Promise.all(settling);
      alone = written.length === 1;
      for (const item of $state.snapshot(written)) { refused = false; if (!await send(item.command, item.id) && !refused) break; }
    } finally { sending = false; alone = false; }
  }
  async function refresh() {
    if (!token || refreshing) return;
    refreshing = true; refreshAfterCommit = false;
    const observationEpoch = commitEpoch; const drafted = draftEpoch;
    const controller = new AbortController(); observation = controller;
    try {
      const response = await fetch(`${endpoint}/state`, { headers: { Authorization: `Bearer ${token}`, ...(data && tag ? { 'If-None-Match': tag } : {}) }, signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10000)]) });
      if (response.status === 401) { rejected = true; token = ''; sessionStorage.removeItem('ac.workspace.access'); }
      const unchanged = response.status === 304 && data;
      if (!response.ok && !unchanged) throw new Error(response.status === 401 ? 'The access key was not accepted.' : `Workspace unavailable (${response.status}).`);
      const snapshot: Workspace = unchanged || await response.json();
      if (controller.signal.aborted) return;
      tag = response.headers.get('ETag') ?? '';
      if (needsLogin || snapshot.actor !== data?.actor) pending = loadPending(snapshot.actor);
      if (drafted !== draftEpoch) refreshAfterCommit = true; else if (!unchanged) written = snapshot.drafts ?? [];
      if (pending?.committed && pending.actor === snapshot.actor && observationEpoch === commitEpoch) { localStorage.removeItem(`ac.pending.actor.${pending.actor}`); pending = null; }
      data = snapshot; connected = true; needsLogin = false; connectionError = ''; updated = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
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
  async function connect() { error = ''; sessionStorage.setItem('ac.workspace.access', token); await refresh(); }
  async function disconnect() {
    observation?.abort(); connected = false; needsLogin = true; showCompany = false;
    token = ''; sessionStorage.removeItem('ac.workspace.access');
  }
  async function send(command: Record<string, unknown>, key: string = crypto.randomUUID()) {
    if (blocked || !data) return false;
    pending = { input: { key, command }, actor: data.actor, opens: alone && command.operation === 'discuss', previousComment: command.operation === 'comment' ? data.comments.filter(c => c.thread === command.thread && c.actor === 'commander').at(-1)?.id ?? null : null };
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
        if ([400, 409, 422].includes(response.status)) { if (loadPending(submission.actor)?.input.key === submission.input.key) localStorage.removeItem(`ac.pending.actor.${submission.actor}`); if (current()) { rejectedCurrent = true; refused = true; pending = null; await refresh(); } }
        throw new Error(result.error ?? 'The operation was rejected. Read the current conversation before trying again.');
      }
      if (data?.actor === submission.actor) { written = written.filter(w => w.id !== submission.input.key); ++draftEpoch; }
      if (current() && submission.opens) selected = result.result.thread;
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
  function compose(board: Board) { selected = ''; target = board.target; }
  function open(id: string) { selected = id; const thread = data?.threads.find(t => t.id === id); if (thread) target = thread.target; }
  function close() { const old = selected; selected = ''; requestAnimationFrame(() => document.querySelector<HTMLButtonElement>(`[data-thread="${CSS.escape(old)}"] .note-content`)?.focus({ preventScroll: true })); }
  function visit(destination: Target) { target = destination; selected = ''; search = ''; mine = false; requestAnimationFrame(() => document.querySelector(`[data-board="${CSS.escape(targetKey(target))}"]`)?.scrollIntoView({ block: 'center', behavior: 'smooth' })); }
  function focusGoal(id: string) { visit({ kind: 'mission', id }); }
  function here() { return location.pathname.slice(root.length).split('/').filter(Boolean).map(decodeURIComponent); }
  function arrive([board, id]: string[]) {
    const thread = data!.threads.find(t => t.id === id);
    const found = boards(data!).find(b => b.key === (board ?? 'main'));
    lost = id ? !thread : !found;
    if (thread) open(thread.id);
    else if (board && found && !id) visit(found.target);
    else { selected = ''; target = { kind: 'main' }; }
    if (!lost) history.replaceState(history.state, '', address);
  }
  onMount(() => {
    token = sessionStorage.getItem('ac.workspace.access') ?? '';
    landing = here();
    try { const saved = JSON.parse(localStorage.getItem('ac.canvas') ?? '{}'); depth = saved.depth === 'overview' ? 'overview' : 'working'; } catch { /* @recovery Disposable view state never changes sources or authority. */ }
    loaded = true; void (token ? refresh() : identify());
    const wake = () => { if (!document.hidden) void refresh(); };
    const timer = setInterval(wake, 3000);
    const back = () => { landing = here(); };
    window.addEventListener('online', wake); document.addEventListener('visibilitychange', wake); window.addEventListener('popstate', back);
    return () => { observation?.abort(); clearInterval(timer); window.removeEventListener('online', wake); window.removeEventListener('popstate', back); document.removeEventListener('visibilitychange', wake); for (const url of imageUrls) URL.revokeObjectURL(url); };
  });
  $effect(() => { if (loaded) localStorage.setItem('ac.canvas', JSON.stringify({ depth })); });
  $effect(() => { if (data && landing) { const at = landing; landing = null; arrive(at); } });
  $effect(() => {
    if (!data || landing || address === location.pathname || (lost && !place.length)) return;
    lost = false; history[place[1] && here()[1] === place[1] ? 'replaceState' : 'pushState'](history.state, '', address);
  });
  $effect(() => {
    const element = top; if (!element) return;
    const update = () => document.documentElement.style.setProperty('--workspace-top', `${element.offsetHeight}px`);
    const observer = new ResizeObserver(update); observer.observe(element); update();
    return () => { observer.disconnect(); document.documentElement.style.removeProperty('--workspace-top'); };
  });
  // An on-screen keyboard that overlays the page shrinks only the visual viewport: fixed panes end where it ends.
  $effect(() => {
    const view = window.visualViewport; if (!view) return;
    const update = () => { const style = document.documentElement.style; style.setProperty('--visible-top', `${view.offsetTop}px`); style.setProperty('--visible-height', `${view.height}px`); style.setProperty('--keyboard', `${Math.max(0, innerHeight - view.offsetTop - view.height)}px`); };
    view.addEventListener('resize', update); view.addEventListener('scroll', update); update();
    return () => { view.removeEventListener('resize', update); view.removeEventListener('scroll', update); };
  });

</script>

<svelte:head><title>Company in conversation · AC</title><meta name="description" content="A shared whiteboard for goals, conversations and useful work." /></svelte:head>
{#snippet statusNotice()}<div class="notice" role="status">{#if pending}<p>{pending.committed ? 'Message saved; waiting for the workspace to update.' : 'A message has no confirmed receipt. Your original input is saved.'}</p>{#if !pending.committed}<button disabled={busy || !connected} onclick={() => void retry()}>Retry saved submission</button>{/if}{:else}<p>{error || connectionError}</p>{/if}{#if data && !connected}<button onclick={() => void refresh()}>Reconnect</button>{/if}{#if error && !pending}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}</div>{/snippet}
<svelte:window onkeydown={e => {
  if (e.defaultPrevented) return;
  if (e.key === 'Escape') { close(); showCompany = false; }
  if (pressed(e) === 'send') { e.preventDefault(); void sendAll(); }
}} />
<div class="shell">
  <div class="top" bind:this={top}><header class="topbar"><a class="wordmark" href={root} onclick={e => { if (!data || e.metaKey || e.ctrlKey || e.shiftKey) return; e.preventDefault(); lost = false; selected = ''; target = { kind: 'main' }; }}>Agent Company</a><div class="connection">{#if data && !needsLogin && written.length}<button class="send-written" title="Ctrl / ⌘ + Shift + Enter" disabled={blocked || sending} onclick={() => void sendAll()}>Send {written.length} written</button>{/if}<span class="dot" class:online={connected}></span><span>{connected ? `Updated ${updated}` : data ? 'Disconnected · showing last observation' : 'Your shared workspace'}</span>{#if data?.overlord}<a href={`${data.overlord}/?from=${encodeURIComponent(location.origin + address)}`}>Terminals</a>{/if}{#if data}<button aria-label="Company and connection" onclick={() => showCompany = !showCompany}>◌</button>{/if}</div></header>{#if data && !needsLogin && (error || connectionError || pending)}{@render statusNotice()}{/if}</div>
  {#if needsLogin || !data}
    <main class="welcome"><h1>Connect to the workspace</h1><p class="welcome-copy">Enter your access key to open the shared workspace.</p><form class="connect" onsubmit={e => { e.preventDefault(); void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={token} disabled={!loaded} required /></label><button class="primary" disabled={!loaded}>Connect</button></form></main>
  {/if}
  {#if data}
    <div hidden={needsLogin}>
    <main class="workspace">
      {#if lost}<p class="scope" role="status">Not found: this address names no conversation or board here. <button onclick={() => lost = false}>Go to the boards</button></p>{/if}
      <Goals {data} focus={focusGoal} {open} />
      <Conditions {data} />
      <h1 class="workspace-title">Conversations</h1>
      <div class="toolbar"><div class="view-switch" aria-label="Detail">{#each [['overview','Overview'],['working','Working']] as [key,label]}<button class:active={depth === key} aria-pressed={depth === key} onclick={() => depth = key as Depth}>{label}</button>{/each}</div><button class="attention-filter" class:active={mine} aria-pressed={mine} onclick={() => mine = !mine}>Needs me <span>{attentionCount}</span></button><label class="search"><span>⌕</span><input aria-label="Find a conversation" placeholder="Find a conversation" bind:value={search} /></label></div>
      {#if mine || search}<p class="scope">Showing {data.threads.length - omitted} of {data.threads.length} conversations · {omitted} hidden by this view. <button onclick={() => { mine = false; search = ''; }}>Show everything</button></p>{/if}
      {#if !main?.session}<p class="main-wait">Main has no active receiver. Your message stays on the board until an owner connects.</p>{/if}
      <div class="canvas" aria-label="Parent whiteboards">{#each visible as board (board.key)}<Whiteboard {data} {board} {depth} {selected} {open} {compose} {outbox} {upload} {loadImage} {connected} {pending} {busy} />{/each}{#if !visible.length}<p class="empty-search">No conversations match this view. Hidden work has not been resolved.</p>{/if}</div>

    </main>
    {#if selectedThread}{#key selectedThread.id}<ThreadPane {data} {connected} {pending} {busy} here={location.origin + address} thread={selectedThread} {send} disabled={blocked} {outbox} {upload} {download} {loadImage} {close} {open} {visit} />{/key}{/if}
    {#if showCompany}<aside class="company-panel" aria-label="Company and connection"><button class="panel-close" aria-label="Close company information" onclick={() => showCompany = false}>×</button><h2>People & responsibility</h2><p class="muted">Connected as {actorName(data, data.actor)}</p><h3>Main</h3><p>{main?.session ? actorName(data, main.session) : 'No active owner'}</p>{#if main}<p class="muted">{main.reason}</p><p class="muted">Binding {main.generation} · {main.sessions.length} enrolled sessions</p>{/if}<details><summary>Registered sessions</summary>{#each data.sessions as session}<p>{session.label} · {session.engine}</p><p class="muted"><code>{session.provider_session}</code></p>{/each}</details><details><summary>Standing and direct authority</summary>{#each data.commissions as c}<p>{c.role} · {c.revoked_at ? 'revoked' : 'active'} · {c.capabilities.join(', ')}</p><p class="muted">{c.reason}</p>{/each}{#each data.grants as grant}<p>{actorName(data, grant.session)} · {grant.revoked_at ? 'revoked' : 'direct grant'}</p><p class="muted">{grant.reason}</p>{/each}</details><button onclick={disconnect}>Disconnect</button></aside>{/if}
    </div>
  {/if}
  {#if (!data || needsLogin) && (error || connectionError || pending)}<div class="detached-notice">{@render statusNotice()}</div>{/if}
</div>

<style>
  :global(*) { box-sizing: border-box; }
  :global(body) { margin: 0; font: 14px/1.45 system-ui, sans-serif; color: #1c1c1c; background: #fff; }
  :global(button), :global(input), :global(textarea), :global(select) { font: inherit; }
  :global(button) { cursor: pointer; color: #1c1c1c; background: #fff; border: 1px solid #bbb; padding: 4px 12px; border-radius: 6px; }
  :global(button:hover) { background: #f6f6f6; }
  :global(button:disabled) { opacity: .5; cursor: default; }
  :global(input), :global(textarea), :global(select) { width: 100%; min-width: 0; color: #1c1c1c; background: #fff; border: 1px solid #bbb; border-radius: 6px; padding: 7px 9px; }
  :global(label) { display: grid; gap: 4px; font-size: 13px; }
  :global(a) { color: #1a4fa0; }
  :global(summary) { list-style: none; }
  :global(summary::-webkit-details-marker) { display: none; }
  :global(summary::before) { content: '▸ '; color: #999; }
  :global(details[open] > summary::before) { content: '▾ '; }
  :global(:focus-visible) { outline: 2px solid #1a4fa0; outline-offset: 2px; }
  :global(.prose) { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.5; }
  :global(.muted) { color: #666; font-size: 12px; line-height: 1.5; }
  :global(.primary) { background: #1c1c1c; color: #fff; border-color: #1c1c1c; }
  :global(code) { overflow-wrap: anywhere; }
  .top { position: sticky; top: 0; z-index: 25; background: #fff; }.topbar { height: 48px; padding: 0 12px; display: flex; justify-content: space-between; align-items: center; gap: 8px; border-bottom: 1px solid #ddd; }
  .wordmark { font-size: 17px; font-weight: 700; text-decoration: none; color: #1c1c1c; white-space: nowrap; }
  .connection { display: flex; align-items: center; gap: 6px; color: #555; font-size: 13px; }.connection button { border: 0; background: none; font-size: 18px; padding: 4px 8px; }.connection .send-written { border: 1px solid #1a5fb4; background: #1a5fb4; color: #fff; font-size: 13px; padding: 4px 10px; white-space: nowrap; }.dot { width: 7px; height: 7px; background: #b45309; border-radius: 50%; }.dot.online { background: #555; }
  .workspace { padding: 12px 16px 36px; }.workspace-title { margin: 22px 0 4px; font-size: 18px; }
  .toolbar { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; padding: 6px 0; border-bottom: 1px solid #eee; }.toolbar { position: sticky; top: var(--workspace-top, 48px); z-index: 7; background: #fff; }.toolbar button { font-size: 13px; min-height: 34px; }.view-switch { display: flex; }.view-switch button { border: 0; border-radius: 0; border-bottom: 3px solid transparent; background: none; padding: 0 14px; min-height: 40px; font-size: 14px; color: #666; }.view-switch button.active { color: #1c1c1c; font-weight: 700; border-bottom-color: #1c1c1c; }.attention-filter.active { background: #1c1c1c; color: #fff; }.attention-filter span { margin-left: 4px; }.search { margin-left: auto; display: flex; align-items: center; gap: 5px; color: #666; }.search input { width: 190px; font-size: 13px; padding: 2px 6px; min-height: 30px; border-color: #ccc; border-radius: 5px; }.scope, .main-wait { margin: 8px 0; font-size: 12px; color: #666; }.scope button { border: 0; background: none; color: #1a4fa0; padding: 0; text-decoration: underline; }.main-wait { padding: 6px 8px; border-left: 3px solid #b45309; background: #fdf3e3; color: #7a4a00; }
  .canvas { display: flex; flex-wrap: wrap; align-items: start; gap: 16px; padding: 12px 0; min-height: 200px; }.empty-search { font-size: 13px; color: #666; }
  .welcome { max-width: 880px; margin: 36px auto; padding: 0 16px; }.welcome h1 { font-size: 22px; margin: 6px 0; }.welcome-copy { color: #666; font-size: 13px; }.connect { display: flex; gap: 8px; align-items: end; max-width: 430px; margin-top: 20px; }.connect label { flex: 1; }
  .company-panel { position: fixed; right: 12px; top: calc(var(--workspace-top, 48px) + 8px); width: 350px; max-width: calc(100vw - 24px); max-height: calc(100dvh - var(--workspace-top, 48px) - 20px); overflow: auto; z-index: 26; border: 1px solid #bbb; border-radius: 6px; background: #fff; box-shadow: 0 4px 18px #0002; padding: 12px 16px; }.company-panel h2 { font-size: 17px; margin: 0; }.company-panel h3 { font-size: 14px; margin: 14px 0 4px; }.company-panel p, .company-panel details { font-size: 13px; overflow-wrap: anywhere; }.company-panel summary { cursor: pointer; }.panel-close { float: right; border: 0; padding: 0 4px; background: none; font-size: 18px; }
  .notice { width: 100%; padding: 6px 10px; background: #fdf3e3; color: #7a4a00; border: 1px solid #dfc79e; display: flex; align-items: center; justify-content: space-between; gap: 8px; font-size: 13px; }.notice p { margin: 0; overflow-wrap: anywhere; }.notice button { font-size: 12px; flex-shrink: 0; }
  @media (max-width: 650px) { .connection .send-written { display: none; } }
  .detached-notice { position: fixed; bottom: 8px; left: 12px; right: 12px; z-index: 35; }
  @media (max-width: 650px) { .topbar { padding: 4px 12px; }.workspace { padding: 8px 12px 24px; }.toolbar { gap: 5px; }.search { width: 100%; margin: 4px 0 0; }.search input { width: 100%; font-size: 16px; }.canvas { gap: 12px; }.notice { flex-wrap: wrap; }.connect { flex-wrap: wrap; }.connection { min-width: 0; }.connection > span:not(.dot) { min-width: 0; max-width: 150px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } }
</style>
