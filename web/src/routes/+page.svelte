<script lang="ts">
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import Plots from '../Plots.svelte';
  import Zoom from '../Zoom.svelte';
  import Sidebar from '../Sidebar.svelte';
  import Decisions from '../Decisions.svelte';
  import Links from '../Links.svelte';
  import { chooseTheme, nextTheme, rememberOverlord, storedTheme, type Theme } from '../theme';
  import { updateFavicon } from '../favicon';
  import { loadOverlordFonts } from '../fonts';
  import ThreadPane from '../ThreadPane.svelte';
  import { actorName, addressOf, keyOfTarget, placeOf, pressed, repositoryAddress, repositoryOf, segmentOf, type Board, type Draft, type ImageRef, type Outbox, type SavedSubmission, type Target, type Workspace } from '../workspace.ts';

  let data = $state<Workspace | null>(null);
  let token = $state('');
  let connected = $state(false);
  let busy = $state(false);
  let loaded = $state(false);
  let error = $state('');
  let connectionError = $state('');
  let tag = '';
  let selected = $state('');
  // The whiteboard zoomed into, by its key; empty is level 0.
  let zoomed = $state('');
  // The repository zoomed into, by its slug; empty with no whiteboard zoomed is the company.
  let repo = $state('');
  let view = $state<'boards' | 'recent' | 'links'>('boards');
  let theme = $state<Theme>(storedTheme());
  let fontsFrom = '';
  $effect(() => { const from = data?.overlord; if (from && from !== fontsFrom) { fontsFrom = from; rememberOverlord(from); loadOverlordFonts(from); } });
  $effect(() => { updateFavicon((data?.decisions?.length ?? 0) > 0); });
  const cycleTheme = () => { theme = nextTheme(theme); chooseTheme(theme); };
  let wide = $state(true);
  $effect(() => { const query = matchMedia('(min-width: 900px)'); const set = () => wide = query.matches; set(); query.addEventListener('change', set); return () => query.removeEventListener('change', set); });
  let collapsed = $state(false);
  let menu = $state(false);
  // Until the first answer about who is looking, an empty frame is drawn and not the access-key form.
  let resolving = $state(true);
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
  const place = $derived(selectedThread && data ? [placeOf(data, selectedThread), selectedThread.id] : zoomed ? [zoomed] : []);
  const address = $derived(!data ? root : place.length ? addressOf(data, root, place[0], place[1]) : repo ? repositoryAddress(root, repo) : root);
  const zoomedBoard = $derived(data?.boards.list.find(b => b.key === zoomed));
  const repository = $derived(data?.repositories.find(r => r.slug === repo));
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
      data = snapshot; connected = true; needsLogin = false; connectionError = '';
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
  function compose(board: Board) { selected = ''; zoomed = board.key; }
  function open(id: string) { selected = id; menu = false; }
  const toggleSide = () => { if (innerWidth >= 900) collapsed = !collapsed; else menu = !menu; };
  function close() { const old = selected; selected = ''; requestAnimationFrame(() => document.querySelector<HTMLButtonElement>(`[data-thread="${CSS.escape(old)}"] .note-content`)?.focus({ preventScroll: true })); }
  function zoomTo(key: string) { zoomed = key; selected = ''; menu = false; if (key) { repo = repositoryOf(data!, key); view = view === 'links' ? 'boards' : view; } scrollTo({ top: 0 }); }
  function enter(slug: string) { repo = slug; zoomed = ''; selected = ''; menu = false; view = 'boards'; scrollTo({ top: 0 }); }
  function company() { repo = ''; zoomed = ''; selected = ''; menu = false; scrollTo({ top: 0 }); }
  function visit(destination: Target) { zoomTo(keyOfTarget(data!, destination)); }
  function here() { return location.pathname.slice(root.length).split('/').filter(Boolean).map(decodeURIComponent); }
  // An address names a repository first, or is one of the company's old board addresses; either way the page then replaces it with the address it draws.
  function arrive(parts: string[]) {
    const known = segmentOf(data!, parts[0]) === 'repository';
    const [slug, board, id] = known ? parts : ['', ...parts];
    const thread = id ? data!.threads.find(t => t.id === id) : undefined;
    const found = !!board && data!.boards.list.some(b => b.key === board && (!slug || b.repository === slug));
    lost = id ? !thread : !!board && !found;
    if (thread) { open(thread.id); zoomed = placeOf(data!, thread); repo = repositoryOf(data!, zoomed); }
    else { selected = ''; zoomed = !id && found ? board : ''; repo = found ? repositoryOf(data!, board) : slug; }
    if (!lost) history.replaceState(history.state, '', address);
  }
  onMount(() => {
    token = sessionStorage.getItem('ac.workspace.access') ?? '';
    landing = here();
    try { collapsed = localStorage.getItem('ac.side') === 'collapsed'; } catch { /* @recovery Disposable view state never changes sources or authority. */ }
    loaded = true; void (token ? refresh() : identify()).finally(() => resolving = false);
    const wake = () => { if (!document.hidden) void refresh(); };
    const timer = setInterval(wake, 3000);
    const back = () => { landing = here(); };
    window.addEventListener('online', wake); document.addEventListener('visibilitychange', wake); window.addEventListener('popstate', back);
    return () => { observation?.abort(); clearInterval(timer); window.removeEventListener('online', wake); window.removeEventListener('popstate', back); document.removeEventListener('visibilitychange', wake); for (const url of imageUrls) URL.revokeObjectURL(url); };
  });
  $effect(() => { if (loaded) { try { localStorage.setItem('ac.side', collapsed ? 'collapsed' : 'open'); } catch { /* @recovery Disposable view state. */ } } });
  $effect(() => { if (data && landing) { const at = landing; landing = null; arrive(at); } });
  $effect(() => {
    if (!data || landing || address === location.pathname || (lost && !place.length)) return;
    lost = false; history[place[1] && here().at(-1) === place[1] ? 'replaceState' : 'pushState'](history.state, '', address);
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

<svelte:head><title>Agent Company</title><meta name="description" content="A shared whiteboard for goals, conversations and useful work." /></svelte:head>
{#snippet statusNotice()}<div class="notice" role="status">{#if pending}<p>{pending.committed ? 'Message saved; waiting for the workspace to update.' : 'A message has no confirmed receipt. Your original input is saved.'}</p>{#if !pending.committed}<button disabled={busy || !connected} onclick={() => void retry()}>Retry saved submission</button>{/if}{:else}<p>{error || connectionError}</p>{/if}{#if data && !connected}<button onclick={() => void refresh()}>Reconnect</button>{/if}{#if error && !pending}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}</div>{/snippet}
<svelte:window onkeydown={e => {
  if (e.defaultPrevented) return;
  if (e.key === 'Escape') { close(); showCompany = false; }
  if (pressed(e) === 'send') { e.preventDefault(); void sendAll(); }
}} />
<div class="shell">
  <div class="top" bind:this={top}><header class="topbar"><a class="wordmark" href={root} onclick={e => { if (!data || e.metaKey || e.ctrlKey || e.shiftKey) return; e.preventDefault(); lost = false; company(); }}>Agent Company</a><div class="connection">{#if data && !needsLogin && written.length}<button class="send-written" title="Ctrl / ⌘ + Shift + Enter" disabled={blocked || sending} onclick={() => void sendAll()}>Send {written.length} written</button>{/if}{#if data && !connected}<span class="dot"></span><span>Disconnected · showing last observation</span>{/if}{#if data?.overlord}<a href={`${data.overlord}/?from=${encodeURIComponent(location.origin + address)}`}>Terminals</a>{/if}{#if data}<button aria-label="Company and connection" onclick={() => showCompany = !showCompany}>◌</button>{/if}</div></header>{#if data && !needsLogin && (error || connectionError || pending)}{@render statusNotice()}{/if}</div>
  {#if needsLogin || (!data && !resolving)}
    <main class="welcome"><h1>Connect to the workspace</h1><p class="welcome-copy">Enter your access key to open the shared workspace.</p><form class="connect" onsubmit={e => { e.preventDefault(); void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={token} disabled={!loaded} required /></label><button class="primary" disabled={!loaded}>Connect</button></form></main>
  {/if}
  {#if data}
    <div hidden={needsLogin} class="frame" class:collapsed>
    <Sidebar {data} {root} {token} {wide} {zoomed} {view} {collapsed} {menu} {theme} {cycleTheme} setView={v => view = v} toggle={toggleSide} {zoomTo} {open} {send} disabled={blocked} {visit} />
    <main class="workspace stage">
      {#if lost}<p class="scope" role="status">Not found: this address names no conversation or board here. <button onclick={() => lost = false}>Go to the boards</button></p>{/if}
      {#if view === 'links'}
        <Links {data} {root} zoom={zoomTo} />
      {:else if !zoomedBoard}
        {#if !wide}<Decisions {data} {root} {send} disabled={blocked} {open} {visit} {enter} repository={repo} />{/if}
        {#if !main?.session}<p class="main-wait">Main has no active receiver. Your message stays on the board until an owner connects.</p>{/if}
        {#if repo && !repository}<p class="scope" role="status">Not found: no repository is called {repo}. <button onclick={company}>Go to the company</button></p>{/if}
        <Plots {data} {root} {open} zoom={zoomTo} {enter} {company} {repo} {outbox} {upload} {loadImage} />
      {:else}
        <Zoom {data} {root} board={zoomedBoard} up={() => { if (repo) enter(repo); else company(); }} {selected} {open} {compose} {outbox} {upload} {loadImage} {connected} {pending} {busy} />
      {/if}
    </main>
    {#if selectedThread}{#key selectedThread.id}<ThreadPane {data} {connected} {pending} {busy} here={location.origin + address} thread={selectedThread} {send} disabled={blocked} {outbox} {upload} {download} {loadImage} {close} {open} {visit} />{/key}{/if}
    {#if showCompany}<aside class="company-panel" aria-label="Company and connection"><button class="panel-close" aria-label="Close company information" onclick={() => showCompany = false}>×</button><h2>People & responsibility</h2><p class="muted">Connected as {actorName(data, data.actor)}</p><h3>Main</h3><p>{main?.session ? actorName(data, main.session) : 'No active owner'}</p>{#if main}<p class="muted">{main.reason}</p><p class="muted">Binding {main.generation} · {main.sessions.length} enrolled sessions</p>{/if}<details><summary>Registered sessions</summary>{#each data.sessions as session}<p>{session.label} · {session.engine}</p><p class="muted"><code>{session.provider_session}</code></p>{/each}</details><details><summary>Standing and direct authority</summary>{#each data.commissions as c}<p>{c.role} · {c.revoked_at ? 'revoked' : 'active'} · {c.capabilities.join(', ')}</p><p class="muted">{c.reason}</p>{/each}{#each data.grants as grant}<p>{actorName(data, grant.session)} · {grant.revoked_at ? 'revoked' : 'direct grant'}</p><p class="muted">{grant.reason}</p>{/each}</details><button onclick={disconnect}>Disconnect</button></aside>{/if}
    </div>
  {/if}
  {#if (!data || needsLogin) && (error || connectionError || pending)}<div class="detached-notice">{@render statusNotice()}</div>{/if}
</div>

<style>
  .top { position: sticky; top: 0; z-index: 25; background: var(--bg); }.topbar { height: 48px; padding: 0 12px; display: flex; justify-content: space-between; align-items: center; gap: var(--g3); border-bottom: 1px solid var(--line); }
  .wordmark { font-size: var(--fs-read); font-weight: 700; letter-spacing: .03em; text-decoration: none; color: var(--fg); white-space: nowrap; }
  .connection { display: flex; align-items: center; gap: var(--g2); color: var(--fg-muted); font-size: var(--fs-ui); }.connection button { background: none; font-size: var(--fs-title); padding: 4px 8px; }.connection .send-written { font-weight: 700; box-shadow: inset 0 0 0 2px var(--fg); font-size: var(--fs-ui); padding: 4px 10px; white-space: nowrap; }.connection .send-written:hover { background: var(--surface-hi); }.dot { width: 7px; height: 7px; background: var(--err); border-radius: 50%; }
  .frame { display: grid; grid-template-columns: 44px minmax(0, 1fr); align-items: start; }
  .frame[hidden] { display: none; }
  .stage { min-width: 0; }
  @media (min-width: 900px) {
    .frame { grid-template-columns: var(--side-w, 340px) minmax(0, 1fr) auto; height: calc(var(--visible-height, 100dvh) - var(--workspace-top, 48px)); grid-template-rows: minmax(0, 1fr); overflow: hidden; align-items: stretch; }
    .frame.collapsed { grid-template-columns: 52px minmax(0, 1fr) auto; }
    .stage { overflow-y: auto; overscroll-behavior: contain; }
  }
  .workspace { padding: 12px 16px 36px; }
  .scope, .main-wait { margin: 8px 0; font-size: var(--fs-ui); color: var(--dim); }.scope button { background: none; color: var(--fg); text-decoration: underline; padding: 0; text-decoration: underline; }.main-wait { padding: 6px 8px; border-left: 3px solid var(--need); background: var(--need-bg); color: var(--need); }
  .welcome { max-width: 880px; margin: 36px auto; padding: 0 16px; }.welcome h1 { font-size: var(--fs-title); margin: 6px 0; }.welcome-copy { color: var(--dim); font-size: var(--fs-body); }.connect { display: flex; gap: var(--g3); align-items: end; max-width: 430px; margin-top: 20px; }.connect label { flex: 1; }.connect button { min-height: var(--ctl-l); }
  .company-panel { position: fixed; right: 12px; top: calc(var(--workspace-top, 48px) + 8px); width: 350px; max-width: calc(100vw - 24px); max-height: calc(100dvh - var(--workspace-top, 48px) - 20px); overflow: auto; z-index: 26; border: 1px solid var(--line-strong); border-radius: var(--r-l); background: var(--row); box-shadow: var(--shade); padding: 12px 16px; }.company-panel h2 { font-size: var(--fs-read); margin: 0; }.company-panel h3 { font-size: var(--fs-body); margin: 14px 0 4px; color: var(--fg-muted); }.company-panel p, .company-panel details { font-size: var(--fs-body); overflow-wrap: anywhere; }.company-panel summary { cursor: pointer; }.panel-close { float: right; padding: 0 4px; background: none; font-size: var(--fs-title); }
  .notice { width: 100%; padding: 6px 10px; background: var(--need-bg); color: var(--need); display: flex; align-items: center; justify-content: space-between; gap: var(--g3); font-size: var(--fs-ui); }.notice p { margin: 0; overflow-wrap: anywhere; }.notice button { font-size: var(--fs-ui); flex-shrink: 0; }
  @media (max-width: 650px) { .connection .send-written { display: none; } }
  .detached-notice { position: fixed; bottom: 8px; left: 12px; right: 12px; z-index: 35; }
  @media (max-width: 650px) { .topbar { padding: 4px 12px; }.workspace { padding: 8px 12px 24px; }.notice { flex-wrap: wrap; }.connect { flex-wrap: wrap; }.connection { min-width: 0; }.connection > span:not(.dot) { min-width: 0; max-width: 150px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } }
</style>
