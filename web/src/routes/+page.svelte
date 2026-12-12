<script lang="ts">
  import { onMount, tick } from 'svelte';
  import SettingsModal from '../../../vendor/overlord/web/src/SettingsModal.svelte';
  import PushSettings from '../PushSettings.svelte';
  import { loadLocalSettings, saveLocalSettings, pushSettingsToHosts, type AppSettings } from '../../../vendor/overlord/web/src/settings';
  import { viewportLayout, summonsSystemKeyboard } from '../../../vendor/overlord/web/src/viewport';
  import { resolve } from '$app/paths';
  import Plots from '../Plots.svelte';
  import Promises from '../Promises.svelte';
  import Retro from '../Retro.svelte';
  import Zoom from '../Zoom.svelte';
  import Sidebar from '../Sidebar.svelte';
  import Composer from '../Composer.svelte';
  import Decisions from '../Decisions.svelte';
  import Goals from '../Goals.svelte';
  import Waiting from '../Waiting.svelte';
  import Links from '../Links.svelte';
  import RepositoryFiles from '../RepositoryFiles.svelte';
  import { chooseTheme, nextTheme, rememberOverlord, storedTheme, type Theme } from '../theme';
  import { updateFavicon } from '../favicon';
  import { loadOverlordFonts } from '../fonts';
  import ThreadPane from '../ThreadPane.svelte';
  import { actorName, addressOf, keyOfTarget, outgoingComments, placeOf, pressed, repositoryAddress, repositoryOf, segmentOf, type Draft, type ImageRef, type Outbox, type Submission, type SavedSubmission, type Target, type Workspace } from '../workspace.ts';

  let data = $state<Workspace | null>(null);
  let token = $state('');
  let connected = $state(false);
  let top = $state<HTMLElement>();
  let busy = $state(false);
  let activeSubmission = $state('');
  let loaded = $state(false);
  let error = $state('');
  let connectionError = $state('');
  let tag = '';
  let reading = $state<{ thread: string; id: string }>();
  let selected = $state('');
  // The whiteboard zoomed into, by its key; empty is level 0.
  let zoomed = $state('');
  // The repository zoomed into, by its slug; empty with no whiteboard zoomed is the company.
  let repo = $state('');
  let view = $state<'boards' | 'recent' | 'links'>('boards');
  let sideMode = $state<'boards' | 'terminals'>('boards');
  let sideKey = $state(0);
  let theme = $state<Theme>(storedTheme());
  let fontsFrom = '';
  $effect(() => { const from = data?.overlord; if (from && from !== fontsFrom) { fontsFrom = from; rememberOverlord(from); loadOverlordFonts(from); } });
  // A redoing card stays on the list but needs no decision, so it carries neither the dot nor the count.
  const waiting = $derived((data?.decisions ?? []).filter(d => data?.questions.find(q => q.id === d.question)?.state !== 'mending').length);
  $effect(() => { updateFavicon(waiting > 0); });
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
  let connection = 0;
  let departing = $state<Submission[]>([]);
  let saved = $state<Submission[]>([]);
  let failures = $state<Record<string, string>>({});
  const outgoing = $derived(data ? outgoingComments(data, saved, departing, pending, busy) : []);
  const unsent = $derived(written.filter(w => !outgoing.some(row => row.id === w.id)));
  let refused = false;
  let landing = $state<string[] | null>(null);
  let lost = $state(false);
  let showCompany = $state(false);
  let filesRepo = $state('');
  let settings = $state<AppSettings>(loadLocalSettings());
  function updateSettings(next: AppSettings) { settings = next; saveLocalSettings(next); if (data?.overlord) void pushSettingsToHosts([data.overlord], next); }
  let wipLimit = $state<number>();
  let wipReason = $state('');
  $effect(() => { if (data && wipLimit === undefined) wipLimit = data.wip.max_open_goals; });
  let retroHour = $state<number>();
  let retroMinute = $state<number>();
  let retroPeriod = $state<number>();
  let retroReason = $state('');
  $effect(() => { if (data && retroHour === undefined) { const [h, m] = data.retro.time_kst.split(':').map(Number); retroHour = h; retroMinute = m; retroPeriod = data.retro.period_hours; } });
  let seatSkip = $state('');
  let seatReason = $state('');
  let seatOn = $state(false);
  let seatVersion = $state(0);
  let seatDirty = $state(false);
  $effect(() => { if (data?.seat && !seatDirty) { seatOn = data.seat.enabled; seatSkip = data.seat.skip.join(','); seatVersion = data.seat.version; } });
  let needsLogin = $state(false);
  let rejected = false;
  let observation: AbortController | undefined;
  let refreshing = false;
  let refreshAfterCommit = false;
  let commitEpoch = 0;
  const imageCache = new Map<string, Promise<string>>();
  const imageUrls = new Set<string>();
  const root = resolve('/');
  const endpoint = `${root.replace(/\/$/, '')}/api`;
  const selectedThread = $derived(data?.threads.find(t => t.id === selected));
  // Match the company-wide decisions and additional conversations shown for this identity.
  const attentionCount = $derived(waiting + (data?.threads.filter(t => t.status.also_needs_me).length ?? 0));
  const place = $derived(selectedThread && data ? [placeOf(data, selectedThread), selectedThread.id] : zoomed ? [zoomed] : []);
  const address = $derived(!data ? root : place.length ? addressOf(data, root, place[0], place[1]) : repo ? repositoryAddress(root, repo) : root);
  const boardPage = () => selected ? undefined : `${view}:${address}:${location.href}`;
  const showNotice = $derived(error || connectionError || (pending && !pending.committed && `${pending.actor}:${pending.input.key}` !== activeSubmission));
  const recovery = $derived(showNotice && !needsLogin && selectedThread && pending && !pending.committed);
  const zoomedBoard = $derived(data?.boards.list.find(b => b.key === zoomed));
  const repository = $derived(data?.repositories.find(r => r.slug === repo));
  const blocked = $derived(busy || !!(pending && !pending.committed) || !connected);
  const outbox: Outbox = {
    get actor() { return data!.actor; }, get connection() { return connection; },
    writes: new Map(), posted: id => !!data?.comments.some(c => c.id === id),
    get outgoing() { return outgoing; }, get failures() { return failures; },
    get items() { return unsent; }, get locked() { return pending && !pending.committed ? pending.input.key : null; }, get sending() { return sending; }, get online() { return !blocked; }, get reason() { return reason; },
    write: (command, id = crypto.randomUUID(), posting) => settle(async () => {
      if (posting) departing = [{ key: id, command }];
      const kept = await draft(id, 0, command);
      if (kept) written = [...written.filter(w => w.id !== id), kept];
      return !!kept;
    }),
    revise: (id, body) => settle(async () => {
      const item = written.find(w => w.id === id);
      if (!item || outbox.locked === id) return false;
      const kept = item.command.body === body ? item : await draft(id, item.revision, { ...$state.snapshot(item.command), body });
      if (kept) delete failures[id];
      if (kept) written = written.map(w => w.id === id ? kept : w);
      return !!kept;
    }),
    remove: id => settle(async () => {
      const item = written.find(w => w.id === id);
      if (!item || outbox.locked === id || !await draft(id, item.revision)) return false;
      delete failures[id];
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
    const epoch = connection;
    try {
      const response = await fetch(`${endpoint}/drafts/${id}${command ? '' : `?revision=${revision}`}`, { method: command ? 'PUT' : 'DELETE', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }, body: command && JSON.stringify({ revision, command }), signal: AbortSignal.timeout(15000) });
      const result = await response.json();
      if (epoch !== connection) return null;
      ++draftEpoch;
      if (response.ok) return result;
      reason = result.error ?? 'The workspace refused it.'; void refresh();
    } catch (cause) { if (epoch === connection) reason = `The workspace could not be reached: ${cause instanceof Error ? cause.message : String(cause)}`; }
    return null;
  }
  // One send for everything written, in the order written, after every open edit is saved; an edit that cannot be saved stops the send, and its input says so. A refused message stays written and the rest still leave.
  async function sendAll(prepare?: () => Promise<boolean>) {
    if (sending || blocked) return;
    const epoch = connection;
    const from = boardPage();
    sending = true;
    try {
      if (prepare && !await prepare()) return;
      for (const save of holds) if (epoch !== connection || !await save()) return;
      await Promise.all(settling);
      if (epoch !== connection) return;
      const openFrom = written.length === 1 && from === boardPage() ? from : undefined;
      departing = $state.snapshot(written).map(({ id, command }) => ({ key: id, command }));
      for (const { key, command } of departing) {
        if (epoch !== connection) break;
        refused = false;
        delete failures[key];
        if (!await send(command, key, openFrom) && !refused) break;
        departing = departing.filter(item => item.key !== key);
      }
    } finally { departing = []; sending = false; }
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
      if (needsLogin || snapshot.actor !== data?.actor) {
        ++connection;
        departing = []; saved = []; failures = {};
        pending = loadPending(snapshot.actor);
      }
      saved = saved.filter(item => !snapshot.comments.some(c => c.id === item.key));
      if (drafted !== draftEpoch) refreshAfterCommit = true; else if (!unchanged) written = snapshot.drafts ?? [];
      if (pending?.committed && pending.actor === snapshot.actor && observationEpoch === commitEpoch &&
          (pending.input.command.operation !== 'comment' || snapshot.comments.some(c => c.id === pending!.input.key))) {
        if (loadPending(pending.actor)?.input.key === pending.input.key) localStorage.removeItem(`ac.pending.actor.${pending.actor}`);
        pending = null;
      }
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
    ++connection; observation?.abort(); connected = false; needsLogin = true; showCompany = false;
    token = ''; sessionStorage.removeItem('ac.workspace.access');
  }
  async function send(command: Record<string, unknown>, key: string = crypto.randomUUID(), openFrom?: string) {
    if (blocked || !data) return false;
    pending = { input: { key, command }, actor: data.actor, previousComment: command.operation === 'comment' ? data.comments.filter(c => c.thread === command.thread && c.actor === 'commander').at(-1)?.id ?? null : null };
    localStorage.setItem(`ac.pending.actor.${data.actor}`, JSON.stringify(pending));
    return await retry(command.operation === 'discuss' ? openFrom : undefined);
  }
  async function retry(openFrom?: string) {
    if (!pending || pending.committed || busy || pending.actor !== data?.actor) return false;
    busy = true; error = '';
    const epoch = connection;
    const submission = pending; activeSubmission = `${submission.actor}:${submission.input.key}`;
    const current = () => epoch === connection && data?.actor === submission.actor && pending?.actor === submission.actor && pending.input.key === submission.input.key;
    try {
      const response = await fetch(`${endpoint}/commands`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }, body: JSON.stringify(submission.input), signal: AbortSignal.timeout(15000) });
      const result = await response.json();
      if (!response.ok) {
        const detail = result.error ?? 'The operation was rejected. Read the current conversation before trying again.';
        if (![400, 409, 422].includes(response.status)) throw new Error(detail);
        const key = submission.input.key;
        if (loadPending(submission.actor)?.input.key === key) localStorage.removeItem(`ac.pending.actor.${submission.actor}`);
        if (current()) {
          refused = true;
          pending = null;
          departing = departing.filter(item => item.key !== key);
          if (written.some(w => w.id === key && w.command.thread === selected)) failures[key] = detail;
          else error = detail;
          await refresh();
        }
        return false;
      }
      if (current()) { written = written.filter(w => w.id !== submission.input.key); ++draftEpoch; }
      if (current() && openFrom && openFrom === boardPage()) selected = result.result.thread;
      submission.committed = true;
      if (loadPending(submission.actor)?.input.key === submission.input.key) localStorage.setItem(`ac.pending.actor.${submission.actor}`, JSON.stringify(submission));
      if (current()) {
        if (submission.input.command.operation === 'comment' && !data?.comments.some(c => c.id === submission.input.key)) saved.push(submission.input);
        pending = { ...submission }; ++commitEpoch; refreshAfterCommit = true;
        await refresh();
      }
      return true;
    } catch (cause) {
      if (current()) error = cause instanceof Error ? cause.message : String(cause);
      return false;
    }
    finally { busy = false; activeSubmission = ''; }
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
  const evidenceCache = new Map<string, Promise<string>>();
  function loadEvidence(id: string): Promise<string> {
    if (!evidenceCache.has(id)) evidenceCache.set(id, (async () => {
      const response = await fetch(`${endpoint}/evidence/${encodeURIComponent(id)}`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(10000) });
      if (!response.ok) throw new Error('Evidence unavailable');
      const result = await response.json();
      if (typeof result.evidence_html !== 'string') throw new Error('Evidence unavailable');
      return result.evidence_html as string;
    })().catch(e => { evidenceCache.delete(id); throw e; }));
    return evidenceCache.get(id)!;
  }
  async function upload(file: File): Promise<ImageRef> {
    if (file.size > 8 * 1024 * 1024) throw new Error('Use an image smaller than 8 MiB.');
    const response = await fetch(`${endpoint}/images`, { method: 'POST', headers: { Authorization: `Bearer ${token}` }, body: file, signal: AbortSignal.timeout(30000) });
    const result = await response.json();
    if (!response.ok) throw new Error(result.error ?? 'The image could not be preserved.');
    return result;
  }

  function open(id: string, decision?: string) {
    if (!decision && selected === id && new URLSearchParams(location.search).has('decision')) history.pushState(history.state, '', address);
    tokenReturn = null;
    reading = decision ? { thread: id, id: decision } : undefined; selected = id; menu = false;
  }
  let tokenReturn = $state<number | null>(null);
  const inlineTokens = $derived(!wide && !menu && !!data?.overlord);
  $effect(() => { if (!inlineTokens) tokenReturn = null; });
  async function toggleTokens() {
    const previous = tokenReturn;
    tokenReturn = previous === null ? window.scrollY : null;
    const restore = window.scrollY === 0;
    await tick();
    if (previous === null) window.scrollTo(0, 0);
    else if (restore) window.scrollTo(0, previous);
  }
  const toggleSide = () => { if (wide) collapsed = !collapsed; else menu = !menu; };
  function close() { const old = selected; selected = ''; requestAnimationFrame(() => document.querySelector<HTMLButtonElement>(`[data-thread="${CSS.escape(old)}"] .note-content`)?.focus({ preventScroll: true })); }
  function scrollToStart() { tokenReturn = null; scrollTo({ top: 0 }); document.querySelector('.stage')?.scrollTo(0, 0); }
  function zoomTo(key: string) { zoomed = key; selected = ''; menu = false; if (!key) repo = ''; if (key) { repo = repositoryOf(data!, key); view = view === 'links' ? 'boards' : view; } scrollToStart(); }
  function enter(slug: string) { repo = slug; zoomed = ''; selected = ''; menu = false; view = 'boards'; scrollToStart(); }
  function company() { repo = ''; zoomed = ''; selected = ''; menu = false; scrollToStart(); }
  function goHome() { company(); view = 'boards'; sideMode = 'boards'; lost = false; ++sideKey; }
  $effect(() => { if (data && !data.overlord && sideMode !== 'boards') sideMode = 'boards'; });
  function visit(destination: Target) { zoomTo(keyOfTarget(data!, destination)); }
  function here() { return location.pathname.slice(root.length).split('/').filter(Boolean).map(decodeURIComponent); }
  // An address names a repository first, or is one of the company's old board addresses; either way the page then replaces it with the address it draws.
  function arrive(parts: string[]) {
    tokenReturn = null;
    const known = segmentOf(data!, parts[0]) === 'repository';
    const [slug, board, id] = known ? parts : ['', ...parts];
    const decision = new URLSearchParams(location.search).get('decision');
    const thread = id ? data!.threads.find(t => t.id === id) : undefined;
    const found = !!board && data!.boards.list.some(b => b.key === board && (!slug || b.repository === slug));
    lost = id ? !thread : !!board && !found;
    if (thread) { open(thread.id, decision ?? undefined); zoomed = placeOf(data!, thread); repo = repositoryOf(data!, zoomed); }
    else { selected = ''; zoomed = !id && found ? board : ''; repo = found ? repositoryOf(data!, board) : slug; }
    if (!lost) history.replaceState(history.state, '', decision ? `${address}?decision=${encodeURIComponent(decision)}` : address);
    if (decision && !thread) tick().then(() => document.querySelector(`[data-decision="${CSS.escape(decision)}"]`)?.scrollIntoView({ block: 'start' }));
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
  // An on-screen keyboard that overlays the page shrinks only the visual viewport.
  // Standalone WebKit underreports that viewport by the status-bar inset at rest, so a short
  // viewport is a keyboard only when a system-keyboard field is focused (overlord's own rule).
  $effect(() => {
    const view = window.visualViewport; if (!view) return;
    let timers: ReturnType<typeof setTimeout>[] = [];
    const update = () => {
      const style = document.documentElement.style;
      const standalone = matchMedia('(display-mode: standalone)').matches || (navigator as unknown as { standalone?: boolean }).standalone === true;
      const active = document.activeElement;
      const editing = (active instanceof HTMLTextAreaElement || active instanceof HTMLInputElement) && summonsSystemKeyboard(active);
      // Overlord resets document scroll here because its fixed shell never scrolls; the phone document does scroll, so a reset would defeat the scroll. The sizing below still docks panes above the keyboard.
      const fullHeight = standalone ? (matchMedia('(orientation: landscape)').matches ? Math.min(screen.width, screen.height) : Math.max(screen.width, screen.height)) : innerHeight;
      const layout = viewportLayout({ standalone, editing, fullHeight, height: view.height, top: view.offsetTop });
      if (standalone && !layout.keyboard) { style.setProperty('--visible-top', '0px'); style.setProperty('--visible-height', `${innerHeight}px`); style.setProperty('--keyboard', '0px'); return; }
      style.setProperty('--visible-top', `${view.offsetTop}px`); style.setProperty('--visible-height', `${view.height}px`); style.setProperty('--keyboard', `${Math.max(0, innerHeight - view.offsetTop - view.height)}px`);
    };
    // iOS focus scrolling can finish after its initial resize events; refit like overlord does.
    const refit = () => { timers.forEach(clearTimeout); update(); timers = [50, 150, 300, 500].map(d => setTimeout(update, d)); };
    update();
    view.addEventListener('resize', update); view.addEventListener('scroll', update);
    window.addEventListener('resize', update); window.addEventListener('scroll', update);
    document.addEventListener('focusin', refit); document.addEventListener('focusout', update);
    return () => { timers.forEach(clearTimeout); view.removeEventListener('resize', update); view.removeEventListener('scroll', update); window.removeEventListener('resize', update); window.removeEventListener('scroll', update); document.removeEventListener('focusin', refit); document.removeEventListener('focusout', update); };
  });

  // While writing, the board menu must not hand focus to Find and raise the system keyboard.
  // A composer counts as editing when its textarea is focused, holds text or composing,
  // has an image attached, or its virtual keyboard is open (even when empty).
  function editingComposer(): HTMLTextAreaElement | null {
    const forms = Array.from(document.querySelectorAll('.composer'));
    // The focused textarea wins; the stage-top composer must not beat a ThreadPane composer the commander is already in.
    for (const form of forms) {
      const ta = form.querySelector<HTMLTextAreaElement>('textarea');
      if (ta && document.activeElement === ta) return ta;
    }
    for (const form of forms) {
      const ta = form.querySelector<HTMLTextAreaElement>('textarea');
      if (!ta) continue;
      if (ta.value.trim() !== '') return ta;
      if (form.querySelector('.thumb')) return ta;
      if (form.querySelector('[role="group"][aria-label="Virtual keyboard"]')) return ta;
    }
    return null;
  }
  let prevMenu = false;
  $effect(() => {
    const cur = menu;
    const wasOpen = prevMenu;
    prevMenu = cur;
    void tick().then(() => {
      const search = document.querySelector<HTMLInputElement>('input[aria-label="Find a conversation"]');
      const editing = editingComposer();
      if (cur) {
        if (!wasOpen && editing) {
          if (document.activeElement === search) search?.blur();
          editing.focus({ preventScroll: true });
        }
      } else if (wasOpen && editing) {
        const active = document.activeElement;
        // Only return to the composer when focus is still with the menu, search, body,
        // or the composer itself, so a tap on stage content is never yanked back.
        if (active === document.body || active === search || active instanceof HTMLButtonElement || !!active?.closest?.('.composer')) editing.focus({ preventScroll: true });
      }
    });
  });
</script>
<svelte:head><title>{attentionCount ? `(${attentionCount}) ` : ''}Agent Company</title><meta name="description" content="A shared whiteboard for goals, conversations and useful work." /></svelte:head>
{#snippet statusNotice()}<div class="notice" class:recovery role="status">{#if pending}<p>{pending.committed ? 'Message saved; waiting for the workspace to update.' : 'A message has no confirmed receipt. Your original input is saved.'}</p>{#if !pending.committed}<button type="button" disabled={busy || !connected} onclick={() => void retry()}>Retry saved submission</button>{/if}{:else}<p>{!connected ? 'Disconnected · showing last observation. ' : ''}{error || connectionError}</p>{/if}{#if data && !connected}<button type="button" onclick={() => void refresh()}>Reconnect</button>{/if}{#if error && !pending}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}</div>{/snippet}
<svelte:window onkeydown={e => {
  if (e.defaultPrevented || (e.key === 'Escape' && document.querySelector('#token-usage')?.matches(':popover-open'))) return;
  if (e.key === 'Escape' && tokenReturn !== null) { void toggleTokens(); return; }
  if (e.key === 'Escape') { close(); showCompany = false; menu = false; }
  if (pressed(e) === 'send') { e.preventDefault(); void sendAll(); }
}} />
<div class="shell">
  <div class="top" bind:this={top}>{#if data && !needsLogin && showNotice && !recovery}{@render statusNotice()}{/if}</div>
  {#if needsLogin || (!data && !resolving)}
    <main class="welcome"><h1>Connect to the workspace</h1><p class="welcome-copy">Enter your access key to open the shared workspace.</p><form class="connect" onsubmit={e => { e.preventDefault(); void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={token} disabled={!loaded} required /></label><button class="primary" disabled={!loaded}>Connect</button></form></main>
  {/if}
  {#if data}
    {#key data.actor}
    <div hidden={needsLogin} class="frame" class:collapsed class:withTokens={inlineTokens && tokenReturn !== null}>
    {#key sideKey}<Sidebar disclosure={inlineTokens ? { expanded: tokenReturn !== null, toggle: toggleTokens } : undefined} {data} {root} {token} {wide} {zoomed} {view} {collapsed} {menu} {theme} {cycleTheme} companyInfo={() => showCompany = !showCompany} setView={v => { tokenReturn = null; view = v; }} toggle={toggleSide} {zoomTo} {open} {send} disabled={blocked} {visit} mode={sideMode} setMode={m => sideMode = m} home={goHome} />{/key}
    <main class="workspace stage board-stack" class:reading={!!selectedThread}>
      {#if repo && repository?.checkout && data.actor === 'commander'}<div class="files-bar"><button type="button" onclick={() => filesRepo = repo}>Files</button></div>{/if}
      {#if unsent.length}<button class="send-written" disabled={blocked || sending} onclick={() => void sendAll()}>Send {unsent.length} written</button>{/if}
      {#if lost}<p class="scope" role="status">Not found: this address names no conversation or board here. <button onclick={() => lost = false}>Go to the boards</button></p>{/if}
      {#if view === 'links'}
        {#if !zoomedBoard}
          <Composer context="board.main" thread={null} target={{ kind: 'main' }} {outbox} {upload} {loadImage} label="New request" placeholder="A new request for the company…" />
          <Decisions {data} {root} {open} {visit} {enter} repository={repo} />
          <Waiting {data} {root} {open} zoom={zoomTo} {enter} {repo} />
        {/if}
        <Links {data} {root} zoom={zoomTo} />
      {:else if !zoomedBoard}
        <Composer context="board.main" thread={null} target={{ kind: 'main' }} {outbox} {upload} {loadImage} label="New request" placeholder="A new request for the company…" />
        <Decisions {data} {root} {open} {visit} {enter} repository={repo} />
        <Goals {data} {root} zoom={zoomTo} {enter} {repo} />
        <Waiting {data} {root} {open} zoom={zoomTo} {enter} {repo} />
        <Retro {data} {open} />
        {#if !main?.session}<p class="main-wait">The company lead has no active receiver. Your message stays on the board until an owner connects.</p>{/if}
        {#if data.wip.full}<p class="main-wait" role="status">WIP limit reached · Close a goal or raise the limit in settings.</p>{/if}
        {#if repo && !repository}<p class="scope" role="status">Not found: no repository is called {repo}. <button onclick={company}>Go to the company</button></p>{/if}
        <Promises {data} {open} />
        <Plots {data} {root} {open} zoom={zoomTo} {enter} {company} {repo} {outbox} {upload} {loadImage} />
      {:else}
        <Zoom {data} {root} board={zoomedBoard} up={() => { if (repo) enter(repo); else company(); }} {selected} {open} {outbox} {upload} {loadImage} {connected} {pending} {busy} />
      {/if}
    </main>
    {#if filesRepo && data.actor === 'commander'}<RepositoryFiles {root} repo={filesRepo} {token} changes={data.files ?? undefined} onclose={() => filesRepo = ''} />{/if}
    {#if selectedThread}{#key selectedThread.id}<ThreadPane recovery={recovery ? statusNotice : undefined} reading={reading?.thread === selected ? reading : undefined} refresh={() => { refreshAfterCommit = true; return refresh(); }} {data} {root} {token} {connected} {pending} {busy} here={location.origin + address} thread={selectedThread} {send} disabled={blocked} {outbox} {upload} {download} {loadImage} {loadEvidence} {close} {open} {visit} home={goHome} />{/key}{/if}
    {#if showCompany}<SettingsModal {settings} syncNote="" desktop={wide} showPush={false} onchange={updateSettings} onclose={() => showCompany = false}><div class="company-settings">{#if data.actor === 'commander'}<PushSettings {endpoint} {root} {token} overlord={data.overlord ?? undefined} />{/if}<h3>Appearance</h3><button onclick={cycleTheme}>Colour mode: {theme}</button><h3>Open goals (WIP)</h3><p>{data.wip.open_goals} open, limit {data.wip.max_open_goals}{data.wip.full ? ' · at the limit; new goals are paused' : ''}.</p>{#if data.actor === 'commander'}<form onsubmit={e => { e.preventDefault(); if (wipLimit !== undefined && wipReason.trim()) void send({ operation: 'wip', limit: wipLimit, reason: wipReason }); }}><label>Limit (1 to 100)<input type="number" min="1" max="100" bind:value={wipLimit} required /></label><label>Reason<input type="text" placeholder="Why this limit" bind:value={wipReason} required maxlength="200" /></label><button>Save limit</button></form>{:else}<p class="muted">Only the commander changes the limit.</p>{/if}<h3>Daily retro</h3><p>Every {data.retro.time_kst} KST, every {data.retro.period_hours}h.</p>{#if data.actor === 'commander'}<form onsubmit={e => { e.preventDefault(); if (retroHour !== undefined && retroMinute !== undefined && retroPeriod !== undefined && retroReason.trim()) void send({ operation: 'retro', hour: retroHour, minute: retroMinute, period_hours: retroPeriod, reason: retroReason }); }}><label>Hour KST (0 to 23)<input type="number" min="0" max="23" bind:value={retroHour} required /></label><label>Minute (0 to 59)<input type="number" min="0" max="59" bind:value={retroMinute} required /></label><label>Period hours (1 to 168)<input type="number" min="1" max="168" bind:value={retroPeriod} required /></label><label>Reason<input type="text" placeholder="Why this schedule" bind:value={retroReason} required maxlength="200" /></label><button>Save schedule</button></form>{:else}<p class="muted">Only the commander changes the schedule.</p>{/if}<h3>Seat loop</h3><p>{data.seat?.enabled ? 'On' : 'Off'}{data.seat?.skip.length ? `, skipping ${data.seat.skip.join(', ')}` : ''}{data.seat?.reason ? `, last: ${data.seat.reason}` : ', never ticked'}.</p>{#if data.actor === 'commander'}<form onsubmit={e => { e.preventDefault(); if (seatReason.trim()) if (seatReason.trim()) { void send({ operation: 'seat_loop', enabled: seatOn, skip: seatSkip.split(',').map(s => s.trim()).filter(Boolean), reason: seatReason, expected: seatVersion }).then(ok => { if (ok) seatDirty = false; }); } }}><label>On<input type="checkbox" bind:checked={seatOn} oninput={() => { seatDirty = true; }} /></label><label>Skip CLIs (comma separated)<input type="text" placeholder="muse,opencode" bind:value={seatSkip} oninput={() => { seatDirty = true; }} /></label><label>Reason<input type="text" placeholder="Why this change" bind:value={seatReason} required maxlength="200" /></label><button>Save seat loop</button></form>{:else}<p class="muted">Only the commander changes the seat loop.</p>{/if}<details><summary>People &amp; responsibility</summary><p class="muted">Connected as {actorName(data, data.actor)}</p><h3>Company lead</h3><p>{main?.session ? actorName(data, main.session) : 'No active owner'}</p>{#if main}<p class="muted">{main.reason}</p><p class="muted">Binding {main.generation} · {main.sessions.length} enrolled sessions</p>{/if}<details><summary>Registered sessions</summary>{#each data.sessions as session}<p>{session.label} · {session.engine}</p><p class="muted"><code>{session.provider_session}</code></p>{/each}</details><details><summary>Standing and direct authority</summary>{#each data.commissions as c}<p>{c.role} · {c.revoked_at ? 'revoked' : 'active'} · {c.capabilities.join(', ')}</p><p class="muted">{c.reason}</p>{/each}{#each data.grants as grant}<p>{actorName(data, grant.session)} · {grant.revoked_at ? 'revoked' : 'direct grant'}</p><p class="muted">{grant.reason}</p>{/each}</details></details><button onclick={disconnect}>Disconnect</button></div></SettingsModal>{/if}
    </div>
    {/key}
  {/if}
  {#if (!data || needsLogin) && showNotice}<div class="detached-notice">{@render statusNotice()}</div>{/if}
</div>

<style>
  .top { position: sticky; top: 0; z-index: 35; }
  .frame { --rail: calc(var(--width-rail) + var(--sl)); display: grid; grid-template-columns: var(--rail) minmax(0, 1fr); align-items: start; }
  .workspace > button { min-height: var(--tap); }
  .frame.withTokens { grid-template-rows: min-content 1fr; }
  .frame.withTokens:has(.reading) { grid-template-columns: var(--rail) minmax(0, 1fr) minmax(0, 1.2fr); }
  .frame.withTokens :global(.pane) { position: sticky; bottom: auto; grid-row: 1 / 3; grid-column: 3; height: calc(var(--visible-height, 100dvh) - var(--workspace-top, 0px)); width: 100%; min-width: 0; }
  @media (max-width: 650px) {
    .frame.withTokens:has(.reading) { grid-template-columns: var(--rail) minmax(0, 1fr); grid-template-rows: min-content minmax(0, 1fr); height: calc(var(--visible-height, 100dvh) - var(--workspace-top, 0px)); }
    .frame.withTokens .reading { display: none; }
    .frame.withTokens :global(.pane) { position: static; grid-row: 2; grid-column: 2; height: 100%; min-height: 0; border-left: 0; }
  }
  .frame[hidden] { display: none; }
  .reading :global(.board-keyboard) { z-index: 4; }
  .stage { grid-column: 2; min-width: 0; }
  @media (min-width: 900px) {
    .frame { --rail: calc(var(--width-collapsed) + var(--sl)); grid-template-columns: var(--side-w, var(--width-sidebar)) minmax(0, 1fr) auto; height: calc(var(--visible-height, 100dvh) - var(--workspace-top, 0px)); grid-template-rows: minmax(0, 1fr); overflow: hidden; align-items: stretch; }
    .frame.collapsed { grid-template-columns: var(--rail) minmax(0, 1fr) auto; }
    .stage { overflow-y: auto; overscroll-behavior: contain; }
  }
  .files-bar { display: flex; justify-content: flex-end; margin: var(--g1) 0 var(--g3); }
  .files-bar button { min-height: var(--tap); padding: var(--g2) var(--g5); text-decoration: underline; text-underline-offset: .12em; }
  .scope, .main-wait { margin: var(--g3) 0; font-size: var(--fs-ui); color: var(--dim); }.scope button { background: none; color: var(--fg); text-decoration: underline; padding: 0; text-decoration: underline; }.main-wait { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding: var(--g2) var(--g3); border-left: 3px solid var(--need); background: var(--need-bg); color: var(--need); }
  .welcome { max-width: var(--width-welcome); margin: var(--g11) auto; padding: 0 var(--g7); }.welcome h1 { font-size: var(--fs-title); margin: var(--g2) 0; }.welcome-copy { color: var(--dim); font-size: var(--fs-body); }.connect { display: flex; gap: var(--g3); align-items: end; max-width: var(--width-login); margin-top: var(--g8); }.connect label { flex: 1; }.connect button { min-height: var(--ctl-l); }
  .company-settings h3 { font-size: var(--fs-body); margin: var(--g6) 0 var(--g1); color: var(--fg-muted); }.company-settings p, .company-settings details { font-size: var(--fs-body); overflow-wrap: anywhere; }.company-settings summary { cursor: pointer; }
  .notice { width: 100%; padding: var(--g2) var(--g4); background: var(--need-bg); color: var(--need); display: flex; align-items: flex-start; justify-content: space-between; gap: var(--g3); font-size: var(--fs-ui); }.notice p { margin: 0; overflow-wrap: anywhere; }.notice button { font-size: var(--fs-ui); flex-shrink: 0; }.notice button[type="button"] { min-height: var(--tap); }
  .notice.recovery { align-items: center; padding: var(--g1) var(--g2); flex-wrap: wrap; gap: var(--g1); }.notice.recovery p { flex: 1 1 130px; }
  .send-written { position: fixed; bottom: var(--g5); left: calc(var(--side-w, var(--width-sidebar)) + var(--g7)); z-index: 10; }
  .detached-notice { position: fixed; bottom: var(--g3); left: var(--g5); right: var(--g5); z-index: 35; }
  @media (max-width: 650px) { .send-written { display: none; } .notice, .connect { flex-wrap: wrap; } }
</style>
