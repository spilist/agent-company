<script lang="ts">
  import { PageRelease } from '../release.svelte.ts';
  import { trackBrowserTimings } from '../browserTimings.svelte.ts';
  import { KeyboardDock } from '../keyboard.svelte.ts';
  import { setContext, onMount, tick } from 'svelte';
  import SettingsModal from '../../../vendor/overlord/web/src/SettingsModal.svelte';
  import ViewportReading from '../ViewportReading.svelte';
  import PushSettings from '../PushSettings.svelte';
  import { loadLocalSettings, saveLocalSettings, pushSettingsToHosts, type AppSettings } from '../../../vendor/overlord/web/src/settings';
  import { snapshot } from '$app/navigation';
  import { attachViewportFit } from '../../../vendor/overlord/web/src/viewport';
  import { resolve } from '$app/paths';
  import Plots from '../Plots.svelte'; import Products from '../Products.svelte';
  import Promises from '../Promises.svelte';
  import Retro from '../Retro.svelte';
  import Zoom from '../Zoom.svelte';
  import { restoreMenuFocus } from '../menu-focus';
  import Sidebar, { type RailPanel } from '../Sidebar.svelte';
  import RailPanelView from '../RailPanel.svelte';
  import { again, firstRead, keepsTag, readsAgain, received, recover, receiptTimeoutMs, takes, takesDrafts } from '../compose.generated';
  import QuestionCard from '../QuestionCard.svelte';
  import Composer from '../Composer.svelte';
  import Decisions from '../Decisions.svelte';
  import Goals from '../Goals.svelte'; import GoalPulses from '../GoalPulses.svelte';
  import Waiting from '../Waiting.svelte';
  import Links from '../Links.svelte';
  import Releases from '../Releases.svelte';
  import RepositoryFiles from '../RepositoryFiles.svelte';
  import { chooseTheme, nextTheme, rememberOverlord, storedTheme, type Theme } from '../theme';
  import { updateFavicon } from '../favicon';
  import { loadOverlordFonts } from '../fonts';
  import Reader, { readerRoute } from '../Reader.svelte';
  import { downloadWiki } from '../wikiLinks.ts';
  import ThreadPane from '../ThreadPane.svelte'; import TerminalPanel from '../TerminalPanel.svelte'; import { terminals } from '../terminal.svelte.ts';
  import { actorName, addressOf, isFirst, keyOfTarget, outgoingComments, placeOf, pressed, repositoryAddress, repositoryOf, segmentOf, type Departing, type Draft, type First, type Outbox, type Question, type Submission, type SavedSubmission, type Target, type Workspace, cachedRead, composing, draftStore, narrow } from '../workspace.ts';
  const dock = setContext(KeyboardDock, new KeyboardDock(() => wide));
  let data = $state.raw<Workspace | null>(null);
  // A phone at the company's own address first reads only its decisions and boards; what needs the full board asks for it once, and the first read is never drawn after it.
  let first = $state<First | null>(null), asked = $state(false), firstTag = '', rooted = false, queued: { actor: string; run: () => void; from?: string } | undefined, carried: { actor: string; thread: string; id: string }[] = []; // carried: decisions open in place on the first view, the last continued in its conversation when the board replaces the view; a control used outside them (not a notice), Back, Write, Send or another identity drops them
  let fullDecisions = $state<ReturnType<typeof Decisions>>();
  const shown = $derived<First | Workspace | null>(data ?? first);
  let receipt = $state(false), restoring = $state(false);
  const needsRecovery = (seen: First) => recover(!!loadPending(seen.actor), composing(seen.actor), first?.actor === seen.actor);
  const firstWanted = (seen: First | null) => firstRead(narrow(), rooted && view === 'boards', !!seen?.written, !!seen && needsRecovery(seen), asked);
  let token = $state(''), accessKey = $state('');
  let connected = $state(false), missed = false; // Safari cancels a request as soon as another page opens while it still shows this one: one network miss of the observation waits for the next.
  const staleAlertMs = 9000; // Three failed 3-second observations after a missed poll become a visible reconnect alert.
  let lastObservationAt = $state(0), disconnectedSince = $state(0), clockNow = $state(Date.now()), connectionKind = $state<'' | 'network' | 'read'>(''); let busy = $state(false), activeSubmission = $state('');
  const connectionAlert = $derived(connectionKind === 'read' || (disconnectedSince > 0 && clockNow - disconnectedSince >= staleAlertMs)); let loaded = $state(false);
  let error = $state(''), connectionError = $state(''), tag = '';
  let reading = $state<{ thread: string; id: string }>(), selected = $state('');
  // The whiteboard zoomed into, by its key; empty is level 0.
  let zoomed = $state('');
  // The repository zoomed into, by its slug; empty with no whiteboard zoomed is the company.
  let repo = $state('');
  let view = $state<'boards' | 'recent' | 'links'>('boards');
  snapshot({ id: 'links', capture: () => view === 'links', restore: links => { if (links) view = 'links'; } });
  let sideMode = $state<'boards' | 'terminals'>('boards'), sideKey = $state(0);
  let theme = $state<Theme>(storedTheme());
  let fontsFrom = '';
  $effect(() => { const from = shown?.overlord; if (from && from !== fontsFrom) { fontsFrom = from; rememberOverlord(from); loadOverlordFonts(from); } });
  // A redoing card stays on the list but needs no decision, so it carries neither the dot nor the count.
  const waiting = $derived((shown?.decisions ?? []).filter(d => shown?.questions.find(q => q.id === d.question)?.state !== 'mending').length);
  $effect(() => { updateFavicon(waiting > 0); });
  const cycleTheme = () => { theme = nextTheme(theme); chooseTheme(theme); };
  let wide = $state(true);
  $effect(() => { const query = matchMedia('(min-width: 900px)'); const set = () => { if (wide !== query.matches) { dock.current?.flush(); } wide = query.matches; }; set(); query.addEventListener('change', set); return () => query.removeEventListener('change', set); });
  let collapsed = $state(false), menu = $state(false);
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
  const root = resolve('/');
  const release = new PageRelease(root, () => busy || sending || !!settling.size || !!holds.size, () => !!terminals.current, () => view, () => shown?.actor);
  onMount(() => release.watch());
  let connection = 0;
  let departing = $state<Departing[]>([]), saved = $state<Submission[]>([]);
  let failures = $state<Record<string, string>>({});
  const outgoing = $derived(data ? outgoingComments(data, saved, departing, pending, activeSubmission) : []);
  const unsent = $derived(written.filter(w => !outgoing.some(row => row.id === w.id)));
  let refused = false;
  const readerNav = readerRoute(), readingPage = $derived(readerNav.active);
  let landing = $state<string[] | null>(null);
  let lost = $state(false);
  let showCompany = $state(false);
  let filesRepo = $state('');
  let settings = $state<AppSettings>(loadLocalSettings());
  function updateSettings(next: AppSettings) { settings = next; saveLocalSettings(next); if (data?.overlord) void pushSettingsToHosts([data.overlord], next); }
  let wipLimit = $state<number>(), wipReason = $state('');
  $effect(() => { if (data && wipLimit === undefined) wipLimit = data.wip.max_open_goals; });
  let retroHour = $state<number>(), retroMinute = $state<number>(), retroPeriod = $state<number>(), retroReason = $state('');
  $effect(() => { if (data && retroHour === undefined) { const [h, m] = data.retro.time_kst.split(':').map(Number); retroHour = h; retroMinute = m; retroPeriod = data.retro.period_hours; } });
  let seatSkip = $state(''), seatReason = $state('');
  let seatOn = $state(false), seatVersion = $state(0), seatDirty = $state(false);
  $effect(() => { if (data?.seat && !seatDirty) { seatOn = data.seat.enabled; seatSkip = data.seat.skip.join(','); seatVersion = data.seat.version; } });
  let needsLogin = $state(false);
  let rejected = false;
  let observation: AbortController | undefined;
  let refreshing = false, refreshAfterCommit = false;
  let commitEpoch = 0;
  const imageUrls = new Set<string>();
  const endpoint = `${root.replace(/\/$/, '')}/api`;
  const selectedThread = $derived(data?.threads.find(t => t.id === selected));
  // Match the company-wide decisions and additional conversations shown for this identity.
  const attentionCount = $derived(waiting + (shown?.threads.filter(t => t.status.also_needs_me).length ?? 0));
  const place = $derived(selectedThread && data ? [placeOf(data, selectedThread), selectedThread.id] : zoomed ? [zoomed] : []);
  const address = $derived(!data ? root : place.length ? addressOf(data, root, place[0], place[1]) : repo ? repositoryAddress(root, repo) : root);
  const boardPage = () => selected ? undefined : `${view}:${address}:${location.href}`;
  const showNotice = $derived(error || (connectionAlert && connectionError) || (pending && !pending.committed && `${pending.actor}:${pending.input.key}` !== activeSubmission));
  const covered = $derived(!wide && (!!selectedThread || !!filesRepo || menu));
  $effect(() => {
    if (dock.current && (needsLogin || (covered && !dock.pane))) {
      const { flush } = dock.current;
      flush();
      dock.release(flush);
    }
  });
  $effect(() => dock.measureBoard());
  const recovery = $derived(showNotice && !needsLogin && selectedThread && pending && !pending.committed);
  const zoomedBoard = $derived(data?.boards.list.find(b => b.key === zoomed));
  const repository = $derived(data?.repositories.find(r => r.slug === repo));
  const blocked = $derived(busy || !!(pending && !pending.committed) || !connected);
  const outbox: Outbox = {
    get actor() { return shown!.actor; }, get connection() { return connection; },
    writes: new Map(), posted: id => !!data?.comments.some(c => c.id === id),
    get outgoing() { return outgoing; }, get failures() { return failures; },
    get items() { return unsent; }, get locked() { return pending && !pending.committed ? pending.input.key : null; }, get sending() { return sending; }, get online() { return !blocked; }, get reason() { return reason; },
    write: (command, id = crypto.randomUUID(), posting) => settle(async () => { carried = [];
      if (posting) departing = [{ key: id, command, saving: true }];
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
  const { loadPending, forget, draft } = draftStore(endpoint, () => token, () => connection, () => ++draftEpoch,
    message => error = message, (message, reread) => { reason = message; if (reread) void refresh(); });
  // One send for everything written, in the order written, after every open edit is saved; an edit that cannot be saved stops the send, and its input says so. A refused message stays written and the rest still leave.
  async function sendAll(prepare?: () => Promise<boolean>) {
    if (sending || blocked) return; carried = [];
    const epoch = connection;
    const from = boardPage();
    sending = true;
    // The draft exists briefly between PUT and POST. A poll spanning that interval cannot tell it from an older draft.
    if (first) { receipt = false; observation?.abort(); }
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
    } finally { departing = []; sending = false; if (first) void refresh(); release.settled(!written.length && (!pending || !!pending.committed)); }
  }
  async function refresh() {
    if (!token || refreshing || (first && sending)) return;
    if (first && needsRecovery(first)) restoring = true;
    refreshing = true; refreshAfterCommit = false;
    const sent = token, firstOnly = !data && firstWanted(first), known = firstOnly ? first && firstTag : data && tag;
    const observationEpoch = commitEpoch, drafted = draftEpoch, controller = new AbortController(); observation = controller; let answered = false;
    try {
      const response = await fetch(`${endpoint}/state`, { headers: { 'AC-View': firstOnly ? 'first' : 'board', Authorization: `Bearer ${sent}`, ...(known ? { 'If-None-Match': known } : {}) }, signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10000)]) });
      // An answer to a key no longer in use belongs to nobody on this page.
      if (controller.signal.aborted || token !== sent) return;
      if (response.status === 401) { rejected = true; clearAccess(); }
      const unchanged = response.status === 304 && (firstOnly ? first : data);
      if (!response.ok && !unchanged) throw new Error(response.status === 401 ? 'The access key was not accepted.' : `Workspace unavailable (${response.status}).`);
      const answer: First | Workspace = unchanged || await response.json();
      if (controller.signal.aborted || token !== sent) return; missed = false; answered = true; lastObservationAt = Date.now(); disconnectedSince = 0; connectionKind = ''; // Any answer, drawn or not, ends a miss; a fault in reading it is no network miss.
      if (firstOnly) { // Drafts, a saved submission or kept text of this identity need the full board from now on, as does an answer that is not a first view.
        if (isFirst(answer) && (answer.written || needsRecovery(answer))) restoring = true;
        if (!isFirst(answer) || !firstWanted(answer)) asked = true;
        if (!isFirst(answer) || !takes(true, firstWanted(answer), !!data)) return;
        if (answer.actor !== first?.actor) { ++connection; queued = undefined; carried = []; receipt = false; pending = null; written = []; failures = {}; }
        firstTag = response.headers.get('ETag') ?? ''; first = answer; restoring = false; connected = true; needsLogin = false; connectionError = ''; return;
      }
      if (isFirst(answer)) throw new Error('Expected the full board.');
      const snapshot = answer, current = drafted === draftEpoch; tag = keepsTag(current) ? response.headers.get('ETag') ?? '' : '';
      if (needsLogin || snapshot.actor !== shown?.actor) { ++connection; departing = []; saved = []; failures = {}; pending = loadPending(snapshot.actor); }
      else if (first && !pending) pending = loadPending(snapshot.actor);
      saved = saved.filter(item => !snapshot.comments.some(c => c.id === item.key));
      if (readsAgain(current)) refreshAfterCommit = true; if (takesDrafts(current, !!unchanged)) written = snapshot.drafts ?? [];
      if (pending?.committed && pending.actor === snapshot.actor && observationEpoch === commitEpoch &&
          (pending.input.command.operation !== 'comment' || snapshot.comments.some(c => c.id === pending!.input.key))) {
        forget(pending);
        pending = null;
      }
      if (!data) release.restore(snapshot.actor, v => view = v);
      restoring = false; data = snapshot; connected = true; needsLogin = false; connectionError = ''; first = null; firstTag = '';
      const kept = carried.at(-1); carried = []; if (queued) { const { actor, run } = queued; queued = undefined; if (actor === snapshot.actor) void tick().then(run); } else if (kept?.actor === snapshot.actor && view === 'boards' && !(menu && !wide) && !inlinePanel && !terminals.current && !showCompany) void tick().then(() => open(kept.thread, kept.id));
    } catch (cause) {
      if (controller.signal.aborted) return; const network = cause instanceof TypeError && !answered;
      if (network && connected && !missed) { missed = true; return; }
      if (connected || !disconnectedSince) disconnectedSince = Date.now(); connected = false;
      connectionKind = network ? 'network' : 'read'; connectionError = cause instanceof Error ? cause.message : String(cause);
    } finally { // The first call waits for the full board it led to, so nothing asks for a key meanwhile.
      refreshing = false; if (refreshAfterCommit) void refresh(); else if (again(firstOnly, !data && firstWanted(first)) || (!!token && token !== sent)) await refresh(); }
    if (rejected) { rejected = false; ++connection; restoring = false; first = null; firstTag = ''; queued = undefined; carried = []; asked = false; if (!await identify() && !token) needsLogin = true; }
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
  function clearAccess() {
    token = '';
    if (readingPage) data = null;
    sessionStorage.removeItem('ac.workspace.access');
  }
  async function disconnect() {
    ++connection; observation?.abort(); connected = false; needsLogin = true; showCompany = false; first = null; firstTag = ''; queued = undefined; asked = false;
    clearAccess();
  }
  function sendFailure(key: string, detail: string) {
    if (written.some(w => w.id === key && w.command.thread === selected)) failures[key] = detail; else error = detail;
  }
  async function send(command: Record<string, unknown>, key: string = crypto.randomUUID(), openFrom?: string) {
    if (blocked || !shown) return false;
    const submission = { input: { key, command }, actor: shown.actor, previousComment: data && command.operation === 'comment' ? data.comments.filter(c => c.thread === command.thread && c.actor === 'commander').at(-1)?.id ?? null : null };
    try { localStorage.setItem(`ac.pending.actor.${submission.actor}`, JSON.stringify(submission)); }
    catch { sendFailure(key, 'Not sent. This browser could not save the request for retry.'); return false; }
    pending = submission;
    return await retry(command.operation === 'discuss' ? openFrom : undefined);
  }
  async function retry(openFrom?: string) {
    if (!pending || pending.committed || busy || pending.actor !== shown?.actor) return false;
    busy = true; error = '';
    const epoch = connection, submission = pending; activeSubmission = `${submission.actor}:${submission.input.key}`;
    const current = () => epoch === connection && shown?.actor === submission.actor && pending?.actor === submission.actor && pending.input.key === submission.input.key;
    try {
      const response = await fetch(`${endpoint}/commands`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }, body: JSON.stringify(submission.input), signal: AbortSignal.timeout(receiptTimeoutMs) });
      const result = await response.json();
      if (!response.ok) {
        const detail = result.error ?? 'The operation was rejected. Read the current conversation before trying again.';
        if (![400, 409, 422].includes(response.status)) throw new Error(detail);
        const key = submission.input.key;
        forget(submission);
        if (current()) {
          refused = true;
          pending = null;
          departing = departing.filter(item => item.key !== key);
          sendFailure(key, detail);
          await refresh();
        }
        return false;
      }
      if (first && (result.key !== submission.input.key || result.actor !== submission.actor || !result.result?.thread)) throw new Error('Could not confirm the request receipt.');
      if (current()) { written = written.filter(w => w.id !== submission.input.key); ++draftEpoch; }
      if (data && current() && openFrom && openFrom === boardPage()) selected = result.result.thread;
      submission.committed = true;
      if (received(!!first, current(), submission.input.command.operation === 'discuss')) {
        forget(submission); pending = null; receipt = true; return true;
      }
      if (loadPending(submission.actor)?.input.key === submission.input.key) localStorage.setItem(`ac.pending.actor.${submission.actor}`, JSON.stringify(submission));
      if (current()) {
        if (submission.input.command.operation === 'comment' && !data?.comments.some(c => c.id === submission.input.key)) saved.push(submission.input);
        pending = { ...submission }; ++commitEpoch; refreshAfterCommit = true;
        await refresh();
      }
      return true;
    } catch (cause) {
      if (current()) { if (first) restoring = true; error = cause instanceof Error ? cause.message : String(cause); }
      return false;
    }
    finally { busy = false; activeSubmission = ''; if (!sending) release.settled(submission.committed); }
  }
  async function download(id: string, title: string) {
    try { await downloadWiki(endpoint, token, id, title); }
    catch (cause) { error = cause instanceof Error ? cause.message : String(cause); }
  }
  const loadImage = cachedRead(id => `${endpoint}/images/${encodeURIComponent(id)}`, () => token, 'Attached image unavailable', async response => { const url = URL.createObjectURL(await response.blob()); imageUrls.add(url); return url; });
  const loadEvidence = cachedRead(id => `${endpoint}/evidence/${encodeURIComponent(id)}`, () => token, 'Evidence unavailable', async response => { const html = (await response.json()).evidence_html; if (typeof html !== 'string') throw new Error('Evidence unavailable'); return html as string; });
  const upload = (file: File) => release.upload(file, endpoint, token);
  function open(id: string, decision?: string) {
    if (!decision && selected === id && new URLSearchParams(location.search).has('decision')) history.pushState(history.state, '', address);
    dismissPanel(); terminals.leave(); reading = decision ? { thread: id, id: decision } : undefined; selected = id; menu = false;
  }
  /** Runs what needs the full board: at once when it is here, otherwise once it is read, for the same identity. */ function need(action?: () => void, keep = false) { if (data) return action?.(); if (!first) return; asked = true; if (!keep) carried = []; if (action) queued = { actor: first.actor, run: action }; if (landing && !landing.length) landing = null; void refresh(); }
  const gate = <A extends unknown[]>(action: (...args: A) => void) => (...args: A) => need(() => action(...args));
  $effect(() => { if ((wide || view !== 'boards') && first && !data) need(undefined, wide && view === 'boards'); });
  const readings = new Map<string, { id: string }>(), readingOf = (id: string) => readings.get(id) ?? readings.set(id, { id }).get(id)!; // A card read first opens once at its grounds, like a conversation opened at a decision.
  let inlinePanel = $state<RailPanel>();
  $effect(() => { if ((inlinePanel === 'Tokens' && !shown?.overlord && shown?.actor !== 'commander') || (inlinePanel === 'Machines' && !shown?.seat?.machines)) inlinePanel = undefined; });
  function dismissPanel() { inlinePanel = undefined; }
  function togglePanel(panel: RailPanel) { inlinePanel = inlinePanel === panel ? undefined : panel; }
  const toggleSide = () => { dismissPanel(); if (wide) collapsed = !collapsed; else menu = !menu; };
  function close() {
    const old = selected;
    selected = '';
    dismissPanel();
    requestAnimationFrame(() => document.querySelector<HTMLButtonElement>(`[data-thread="${CSS.escape(old)}"] .note-content`)?.focus({ preventScroll: true }));
  }
  function scrollToStart() { dismissPanel(); terminals.leave(); document.querySelector('.stage')?.scrollTo(0, 0); }
  function zoomTo(key: string) { zoomed = key; selected = ''; menu = false; if (!key) repo = ''; if (key) { repo = repositoryOf(data!, key); view = view === 'links' ? 'boards' : view; } scrollToStart(); }
  function enter(slug: string) { repo = slug; zoomed = ''; selected = ''; menu = false; view = 'boards'; scrollToStart(); }
  function company() { repo = ''; zoomed = ''; selected = ''; menu = false; scrollToStart(); }
  function goHome() { company(); view = 'boards'; sideMode = 'boards'; lost = false; ++sideKey; } Object.assign(terminals, { prepare: () => { dismissPanel(); menu = false; }, list: () => { dismissPanel(); sideMode = 'terminals'; if (wide) collapsed = false; else menu = true; } });
  $effect(() => { if (shown && !shown.overlord) { if (sideMode !== 'boards') sideMode = 'boards'; terminals.current = null; } });
  function visit(destination: Target) { zoomTo(keyOfTarget(data!, destination)); }
  function here() { return location.pathname.slice(root.length).split('/').filter(Boolean).map(decodeURIComponent); }
  // An address names a repository first, or is one of the company's old board addresses; either way the page then replaces it with the address it draws.
  function arrive(parts: string[]) {
    dismissPanel();
    const known = segmentOf(data!, parts[0]) === 'repository';
    const [slug, board, id] = known ? parts : ['', ...parts];
    const query = new URLSearchParams(location.search); const decision = query.get('decision');
    const thread = id ? data!.threads.find(t => t.id === id) : undefined;
    const found = !!board && data!.boards.list.some(b => b.key === board && (!slug || b.repository === slug));
    lost = id ? !thread : !!board && !found;
    if (thread) { open(thread.id, decision ?? undefined); zoomed = placeOf(data!, thread); repo = repositoryOf(data!, zoomed); }
    else { selected = ''; zoomed = !id && found ? board : ''; repo = found ? repositoryOf(data!, board) : slug; }
    if (!lost) history.replaceState(history.state, '', decision ? `${address}?decision=${encodeURIComponent(decision)}` : thread && query.has('conversation') ? address + '?conversation' : address);
    if (decision && !thread) tick().then(() => document.querySelector(`[data-decision="${CSS.escape(decision)}"]`)?.scrollIntoView({ block: 'start' }));
  }
  const loginVisible = $derived(needsLogin || (!shown && !resolving && !(readingPage && token)));
  const timings = trackBrowserTimings(() => shown?.actor, () => loginVisible);
  onMount(() => {
    token = sessionStorage.getItem('ac.workspace.access') ?? '';
    if (!readingPage) { landing = here(); if (new URLSearchParams(location.search).has('links')) view = 'links'; } rooted = !readingPage && !here().length && !location.search && !release.resuming;
    const stopTiming = timings.start(rooted);
    try { collapsed = localStorage.getItem('ac.side') === 'collapsed'; } catch { /* @recovery Disposable view state never changes sources or authority. */ }
    loaded = true; void (token ? refresh() : identify()).finally(() => resolving = false);
    const wake = () => { if (!document.hidden) void refresh(); };
    const timer = setInterval(wake, 3000), clock = setInterval(() => { clockNow = Date.now(); }, 1000); const back = () => { if (readerNav.popped() || terminals.popped()) return; queued = undefined; carried = []; if (!readingPage) { landing = here(); if (landing.length || location.search) need(); } };
    window.addEventListener('online', wake); document.addEventListener('visibilitychange', wake); window.addEventListener('popstate', back);
    return () => { stopTiming(); observation?.abort(); clearInterval(timer); clearInterval(clock); window.removeEventListener('online', wake); window.removeEventListener('popstate', back); document.removeEventListener('visibilitychange', wake); for (const url of imageUrls) URL.revokeObjectURL(url); };
  });
  $effect(() => { if (loaded) { try { localStorage.setItem('ac.side', collapsed ? 'collapsed' : 'open'); } catch { /* @recovery Disposable view state. */ } } });
  $effect(() => { if (data && landing) { const at = landing; landing = null; arrive(at); } });
  $effect(() => {
    if (readingPage || !data || landing || address === location.pathname || (lost && !place.length)) return;
    lost = false; history[terminals.left() || (place[1] && here().at(-1) === place[1]) ? 'replaceState' : 'pushState']({ ...history.state, terminal: undefined }, '', address);
  });
  onMount(() => {
    const detach = attachViewportFit();
    return () => {
      detach();
      document.body.classList.remove('kb');
      for (const name of ['--app-height', '--app-top']) document.documentElement.style.removeProperty(name);
    };
  });
  const panelCovered = $derived(!wide && (menu || showCompany || !!filesRepo || !!terminals.current));
  let wasCovered = false;
  $effect.pre(() => {
    const cur = panelCovered;
    const previous = wasCovered;
    wasCovered = cur;
    if (cur && !previous) dock.current?.flush();
    if (!showCompany && !filesRepo) void tick().then(() => restoreMenuFocus(cur, previous, dock.current?.editor));
  });
</script>
<svelte:head><title>{attentionCount ? `(${attentionCount}) ` : ''}Agent Company</title><meta name="description" content="A shared whiteboard for goals, conversations and useful work." /></svelte:head>
{#snippet statusNotice()}<div class="notice" class:recovery role="status">{#if pending}<p>{pending.committed ? 'Message saved; waiting for the workspace to update.' : 'A message has no confirmed receipt. Your original input is saved.'}</p>{#if !pending.committed}<button type="button" disabled={busy || !connected} onclick={() => void retry()}>Retry saved submission</button>{/if}{:else}<p>{shown && !connected && connectionAlert ? 'Disconnected · showing last observation. ' : ''}{error || (connectionAlert ? connectionError : '')}</p>{/if}{#if !connected && (connectionAlert || pending) && (shown || (readingPage && token && !needsLogin))}<button type="button" onclick={() => void refresh()}>Reconnect</button>{/if}{#if error && !pending}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}</div>{/snippet}
<svelte:window onclickcapture={e => { const at = e.target instanceof Element ? e.target : null, card = at?.closest('[data-decision]')?.getAttribute('data-decision') ?? undefined; if (!card && (!at?.closest('a, button, input, textarea, select, summary, label, [role="button"]') || at.closest('.notice'))) return; if (queued?.from && queued.from !== card) queued = undefined; const hit = carried.find(c => c.id === card); carried = hit ? [...carried.filter(c => c !== hit), hit] : card ? carried : []; }} onkeydown={e => {
  if (e.defaultPrevented) return;
  if (e.key === 'Escape' && inlinePanel) { e.preventDefault(); dismissPanel(); return; }
  if (readingPage) return;
  if (e.key === 'Escape' && showCompany) { showCompany = false; return; }
  if (e.key === 'Escape' && terminals.current) { terminals.close(); return; }
  if (e.key === 'Escape') { close(); menu = false; }
  if (pressed(e) === 'send') { e.preventDefault(); void sendAll(); }
}} />
<div class="shell" class:withPanel={!!inlinePanel}>
  <div class="top">{#if restoring}<div class="notice update" role="status">Loading the full board to recover saved drafts or check delivery.</div>{/if}{#if release.ready && !terminals.current}<div role="status" class="notice update">New version ready</div>{/if}{#if shown && !needsLogin && showNotice && !recovery}{@render statusNotice()}{/if}{#if shown && !needsLogin && !connected && !showNotice}<p class="stale-bar" role="status">Last updated {Math.max(0, Math.round((clockNow - (lastObservationAt || clockNow)) / 1000))}s ago · reconnecting…</p>{/if}{#if shown && !needsLogin}<RailPanelView data={shown} {root} {token} open={gate(open)} active={inlinePanel} whole={() => need()} />{/if}</div>
  {#if loginVisible}
    <main class="welcome"><h1>Connect to the workspace</h1><p class="welcome-copy">Enter your access key to open the shared workspace.</p><form class="connect" onsubmit={e => { e.preventDefault(); token = accessKey; accessKey = ''; if (readingPage) needsLogin = false; void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={accessKey} disabled={!loaded} required /></label><button class="primary" disabled={!loaded}>Connect</button></form></main>
  {/if}
  {#snippet readOnly(question: Question)}<QuestionCard {root} data={shown!} {question} reading={readingOf(question.id)} send={async () => false} disabled visit={gate(visit)} {upload} {loadImage} {loadEvidence} answer={() => { need(() => open(question.thread, question.id)); if (queued) queued.from = question.id; }} />{/snippet}
  {#if readingPage}
    {#if token && !needsLogin}
      {#key token}<main class="stage reader-stage"><Reader route={readerNav} origin={readerNav.embedded ? (filesRepo ? 'Files' : view === 'links' ? 'Links' : 'Back') : undefined} {root} {data} {token} boardFailed={!!connectionError} {download} {loadImage} disabled={blocked} /></main>{/key}
    {/if}
  {/if}{#if shown && (!readingPage || readerNav.embedded)}
    {#key shown.actor}
    <div hidden={needsLogin || readingPage} class="frame" style:--board-dock={dock.boardHeight + 'px'} class:collapsed class:railVisible={!!shown.overlord}>
    {#key sideKey}<Sidebar whole={() => need()} disclosure={{ active: inlinePanel, toggle: togglePanel }} data={shown} {root} {token} {wide} {zoomed} {view} {collapsed} {menu} {theme} {cycleTheme} companyInfo={gate(() => { dismissPanel(); showCompany = !showCompany; })} setView={v => { const go = () => { dismissPanel(); view = v; if (v === 'links') { selected = ''; scrollToStart(); } }; if (v === 'boards') go(); else need(go); }} toggle={toggleSide} zoomTo={gate(zoomTo)} open={gate(open)} {send} disabled={blocked} visit={gate(visit)} mode={sideMode} setMode={m => { dismissPanel(); sideMode = m; }} home={goHome} />{/key}
    <main class="workspace stage board-stack" class:reading={!!selectedThread} inert={covered || !!terminals.current}>
      {#if view !== 'links' && !zoomedBoard}
        <Composer grouped context="board.main" thread={null} target={{ kind: 'main' }} {outbox} {upload} {loadImage} label="New request" placeholder="Request…" />
      {/if}
      {#if !data}<p class="scope first-read" role="status">{asked ? (connectionError ? `The full board could not be read: ${connectionError}` : 'Loading the full board…') : ''}{#if receipt && !asked}<span>Request received.</span>{/if}<button type="button" disabled={asked} onclick={() => need()}>Open goals and conversations</button></p>
        <Decisions loadHistory={gate(() => fullDecisions?.showHistory())} data={shown} {root} open={gate(open)} visit={gate(visit)} enter={gate(enter)} push={connected && !showCompany && shown.actor === 'commander' ? { endpoint, token } : undefined} grounds={readOnly} follow={(question, on) => { carried = carried.filter(c => c.id !== question.id); if (!on && queued?.from === question.id) queued = undefined; if (on && first) { queued = undefined; carried.push({ actor: first.actor, thread: question.thread, id: question.id }); } }} /><GoalPulses data={shown} {root} open={gate(open)} zoom={gate(zoomTo)} />
      {:else if view === 'links'}
        <Links read={readerNav.open} {data} {root} {endpoint} {token} zoom={zoomTo} />
      {:else}
        {#if repo && repository?.checkout && data.actor === 'commander'}<div class="files-bar"><button type="button" onclick={() => filesRepo = repo}>Files</button></div>{/if}
        {#if unsent.length}<button class="send-written" disabled={blocked || sending} onclick={() => void sendAll()}>Send {unsent.length} written</button>{/if}
        {#if lost}<p class="scope" role="status">Not found: this address names no conversation or board here. <button onclick={() => lost = false}>Go to the boards</button></p>{/if}
        {#if !zoomedBoard}
          <Decisions bind:this={fullDecisions} archive={data} {data} {root} {open} {visit} {enter} repository={repo} push={connected && !showCompany && !repo && data.actor === 'commander' ? { endpoint, token } : undefined} />
          <Goals {data} {root} {open} zoom={zoomTo} {enter} {repo} />
          <Waiting {data} {root} {open} zoom={zoomTo} {enter} {repo} />
          {#if repository && data.actor === 'commander'}{#key repository.slug}<Releases {repository} sessions={data.sessions} {send} disabled={blocked} />{/key}{:else if !repo}<Products {data} {root} {open} zoom={zoomTo} {enter} />{/if}
          <Retro {data} {open} />
          {#if !main?.session}<p class="main-wait">The company lead has no active receiver. Your message stays on the board until an owner connects.</p>{/if}
          {#if data.wip.full}<p class="main-wait" role="status">WIP limit reached · Close a goal or raise the limit in settings.</p>{/if}
          {#if repo && !repository}<p class="scope" role="status">Not found: no repository is called {repo}. <button onclick={company}>Go to the company</button></p>{/if}
          <Promises {data} {open} />
          <Plots {data} {root} {open} zoom={zoomTo} {enter} {company} {repo} {outbox} {upload} {loadImage} />
        {:else}
          <Zoom {data} {root} board={zoomedBoard} up={() => { if (repo) enter(repo); else company(); }} {selected} {open} {outbox} {upload} {loadImage} {connected} {pending} {busy} />
        {/if}
      {/if}
    </main>
    {#if filesRepo && data?.actor === 'commander'}<RepositoryFiles read={readerNav.open} {root} repo={filesRepo} {token} changes={data.files ?? undefined} onclose={() => filesRepo = ''} />{/if}{#if terminals.current && shown.overlord}<TerminalPanel page={shown.overlord} target={terminals.current} here={location.origin + address} onclose={() => terminals.close()} />{/if}
    {#if selectedThread && data}{#key selectedThread.id}<div class="under" inert={!!terminals.current}><ThreadPane recovery={recovery ? statusNotice : undefined} reading={reading?.thread === selected ? reading : undefined} refresh={() => { refreshAfterCommit = true; return refresh(); }} {data} {root} {token} {connected} {pending} {busy} here={location.origin + address} thread={selectedThread} {send} disabled={blocked} {outbox} {upload} {download} {loadImage} {loadEvidence} {close} {open} {visit} /></div>{/key}{/if}
    {#if showCompany && data}<SettingsModal {settings} syncNote="" desktop={wide} showPush={false} showTheme={false} onchange={updateSettings} onclose={() => showCompany = false}><div class="company-settings"><h3>Client release</h3><code>{release.version}</code>{#if !wide}<ViewportReading />{/if}{#if data.actor === 'commander'}<PushSettings {endpoint} {root} {token} overlord={data.overlord ?? undefined} />{/if}<h3>Appearance</h3><button onclick={cycleTheme}>Colour mode: {theme}</button><h3>Open goals (WIP)</h3><p>{data.wip.open_goals} open, limit {data.wip.max_open_goals}{data.wip.full ? ' · at the limit; new goals are paused' : ''}.</p>{#if data.actor === 'commander'}<form onsubmit={e => { e.preventDefault(); if (wipLimit !== undefined && wipReason.trim()) void release.saving(e.currentTarget, send({ operation: 'wip', limit: wipLimit, reason: wipReason })); }}><label>Limit (1 to 100)<input type="number" min="1" max="100" bind:value={wipLimit} required /></label><label>Reason<input type="text" placeholder="Why this limit" bind:value={wipReason} required maxlength="200" /></label><button>Save limit</button></form>{:else}<p class="muted">Only the commander changes the limit.</p>{/if}<h3>Daily retro</h3><p>Every {data.retro.time_kst} KST, every {data.retro.period_hours}h.</p>{#if data.actor === 'commander'}<form onsubmit={e => { e.preventDefault(); if (retroHour !== undefined && retroMinute !== undefined && retroPeriod !== undefined && retroReason.trim()) void release.saving(e.currentTarget, send({ operation: 'retro', hour: retroHour, minute: retroMinute, period_hours: retroPeriod, reason: retroReason })); }}><label>Hour KST (0 to 23)<input type="number" min="0" max="23" bind:value={retroHour} required /></label><label>Minute (0 to 59)<input type="number" min="0" max="59" bind:value={retroMinute} required /></label><label>Period hours (1 to 168)<input type="number" min="1" max="168" bind:value={retroPeriod} required /></label><label>Reason<input type="text" placeholder="Why this schedule" bind:value={retroReason} required maxlength="200" /></label><button>Save schedule</button></form>{:else}<p class="muted">Only the commander changes the schedule.</p>{/if}<h3>Seat loop</h3><p>{data.seat?.enabled ? 'On' : 'Off'}{data.seat?.skip.length ? `, skipping ${data.seat.skip.join(', ')}` : ''}{data.seat?.unknown_skip?.length ? ` (${data.seat.unknown_skip.join(', ')} names no known machine and skips nothing)` : ''}{data.seat?.reason ? `, last: ${data.seat.reason}` : ', never ticked'}.</p>{#if data.actor === 'commander'}<form onsubmit={e => { e.preventDefault(); if (seatReason.trim()) if (seatReason.trim()) { void release.saving(e.currentTarget, send({ operation: 'seat_loop', enabled: seatOn, skip: seatSkip.split(',').map(s => s.trim()).filter(Boolean), reason: seatReason, expected: seatVersion })).then(ok => { if (ok) seatDirty = false; }); } }}><label>On<input type="checkbox" bind:checked={seatOn} oninput={() => { seatDirty = true; }} /></label><label>Skip CLIs (comma separated)<input type="text" placeholder="muse,opencode@MACHINE" title="CLI skips it on every machine, CLI@MACHINE on that machine only" bind:value={seatSkip} oninput={() => { seatDirty = true; }} /></label><label>Reason<input type="text" placeholder="Why this change" bind:value={seatReason} required maxlength="200" /></label><button>Save seat loop</button></form>{:else}<p class="muted">Only the commander changes the seat loop.</p>{/if}<details><summary>People &amp; responsibility</summary><p class="muted">Connected as {actorName(data, data.actor)}</p><h3>Company lead</h3><p>{main?.session ? actorName(data, main.session) : 'No active owner'}</p>{#if main}<p class="muted">{main.reason}</p><p class="muted">Binding {main.generation} · {main.sessions.length} enrolled sessions</p>{/if}<details><summary>Registered sessions</summary>{#each data.sessions as session}<p>{session.label} · {session.engine}</p><p class="muted"><code>{session.provider_session}</code></p>{/each}</details><details><summary>Standing and direct authority</summary>{#each data.commissions as c}<p>{c.role} · {c.revoked_at ? 'revoked' : 'active'} · {c.capabilities.join(', ')}</p><p class="muted">{c.reason}</p>{/each}{#each data.grants as grant}<p>{actorName(data, grant.session)} · {grant.revoked_at ? 'revoked' : 'direct grant'}</p><p class="muted">{grant.reason}</p>{/each}</details></details><button onclick={disconnect}>Disconnect</button></div></SettingsModal>{/if}
    </div>
    {/key}
  {/if}
  {#if !needsLogin && !panelCovered && (dock.pane || !covered) && dock.host === 'shell' && dock.current}<div class="keyboard">{@render dock.current.keys()}</div>{/if}
  {#if (!shown || needsLogin) && showNotice}<div class="detached-notice">{@render statusNotice()}</div>{/if}
</div>
<style>
  :global(html:has(.shell)), :global(body:has(.shell)) { overflow: hidden; overscroll-behavior: none; }
  .shell :global(.keyboard) { flex: none; padding: var(--g3) var(--g5) var(--space-dock); background: var(--bg); }
  .shell :global(.keyboard .vkb) { padding-bottom: 0; }
  .shell { position: relative; top: var(--app-top, 0px); height: var(--app-height, 100dvh); max-height: min(100vh, 100dvh + var(--st)); display: flex; flex-direction: column; overflow: hidden; }
  .top { flex: none; }
  .frame { --rail: calc(var(--width-rail) + var(--sl)); display: grid; grid-template-columns: var(--rail) minmax(0, 1fr); grid-template-rows: minmax(0, 1fr); flex: 1; min-height: 0; contain: layout; overflow: hidden; }
  .workspace > button { min-height: var(--tap); }
  .shell :global(.rail-panel) { flex: none; }
  @media (max-height: 740px) { .top:has(+ .frame + .keyboard) :global(.rail-panel .display) { max-height: var(--tap); } }
  @media (max-height: 500px) { .top:has(+ .frame + .keyboard) :global(.rail-panel) { padding-top: 0; } }
  @media (max-width: 899px) {
    .shell > .keyboard { padding: 0 0 var(--space-dock); }
    .frame:has(+ .keyboard) :global(.pane > .composer) { padding-bottom: var(--g2); }
    .shell > .keyboard :global(.vkb) { --kh-base: min(max(41px, 10.2cqi), max(26px, 5.4dvh)); --kf: clamp(14px, 3.6cqi, 18px); --khint: clamp(8px, 2.1cqi, 10px); }
    .frame .reading { grid-area: 1 / 2 / -1 / -1; }
    .frame.railVisible :global(.pane) { position: static; grid-area: -2 / 2; min-height: 0; min-width: 0; border-left: 0; }
    .shell.withPanel .frame :global(.pane > .owner) { padding-top: var(--g1); }
  }
  .frame[hidden] { display: none; } .under { display: contents; } /* The conversation keeps its grid cell under a terminal, out of focus and reading order. */
  .reading :global(.board-keyboard) { z-index: 4; }
  .stage { grid-column: 2; height: calc(100% - var(--board-dock) - var(--stage-inset, 0px)); min-width: 0; overflow-y: auto; overscroll-behavior: contain; }
  .stage[inert] { overflow: hidden; isolation: isolate; }
  @media (max-width: 899px) {
    .frame:not(:has(+ .keyboard)) .stage { --stage-inset: var(--space-inset); }
    .top:has(.notice) { padding-top: var(--space-inset-top); }
    .top:has(.update) :global(.rail-panel), .top:has(.update) + .frame :global(:is(.pane > .owner, .side .toolbar, .side .panel)) { padding-top: var(--g1); }
    .frame .stage { padding-top: var(--g3); }
    .top:not(:has(.notice)) + .stage { margin-top: var(--space-inset-top); }
    .shell > .stage { margin-bottom: var(--space-inset); }
    .top:not(:has(.notice)) + .frame:not(.withPanel) .stage,
    .top:not(:has(.notice)) + .frame .reading { margin-top: var(--space-inset-top); height: calc(100% - var(--space-inset-top) - var(--board-dock) - var(--stage-inset, 0px)); }
  }
  @media (min-width: 900px) {
    .frame { --rail: calc(var(--width-collapsed) + var(--sl)); grid-template-columns: var(--side-w, var(--width-sidebar)) minmax(0, 1fr) auto; }
    .frame.collapsed { grid-template-columns: var(--rail) minmax(0, 1fr) auto; }
  }
  .files-bar { display: flex; justify-content: flex-end; margin: var(--g1) 0 var(--g3); }
  .files-bar button { min-height: var(--tap); padding: var(--g2) var(--g5); text-decoration: underline; text-underline-offset: .12em; }
  .first-read span { margin-right: var(--g3); }
  .scope, .main-wait { margin: var(--g3) 0; font-size: var(--fs-ui); color: var(--dim); }.scope button { background: none; color: var(--fg); text-decoration: underline; padding: 0; text-decoration: underline; }.main-wait { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding: var(--g2) var(--g3); border-left: 3px solid var(--need); background: var(--need-bg); color: var(--need); }
  .welcome { overflow: auto; max-width: var(--width-welcome); margin: var(--g11) auto; padding: 0 var(--g7); }.welcome h1 { font-size: var(--fs-title); margin: var(--g2) 0; }.welcome-copy { color: var(--dim); font-size: var(--fs-body); }.connect { display: flex; gap: var(--g3); align-items: end; max-width: var(--width-login); margin-top: var(--g8); }.connect label { flex: 1; }.connect button { min-height: var(--ctl-l); }
  .company-settings h3 { font-size: var(--fs-body); margin: var(--g6) 0 var(--g1); color: var(--fg-muted); }.company-settings code, .company-settings p, .company-settings details { font-size: var(--fs-body); overflow-wrap: anywhere; }.company-settings summary { cursor: pointer; }
  .notice { width: 100%; padding: var(--g2) var(--g4); background: var(--need-bg); color: var(--need); display: flex; align-items: flex-start; justify-content: space-between; gap: var(--g3); font-size: var(--fs-ui); }.notice p { margin: 0; overflow-wrap: anywhere; }.notice button { font-size: var(--fs-ui); flex-shrink: 0; }.notice button[type="button"] { min-height: var(--tap); }
  .notice.update { color: var(--fg); background: var(--surface-hi); justify-content: center; }
  .notice.recovery { align-items: center; padding: var(--g1) var(--g2); flex-wrap: wrap; gap: var(--g1); }.notice.recovery p { flex: 1 1 130px; }
  .stale-bar { margin: 0; padding: var(--g1) var(--g4); font-size: var(--fs-meta); color: var(--dim); text-align: center; }.send-written { position: fixed; bottom: var(--g5); left: calc(var(--side-w, var(--width-sidebar)) + var(--g7)); z-index: 10; }
  .detached-notice { position: fixed; bottom: var(--g3); left: var(--g5); right: var(--g5); z-index: 35; }
  @media (max-width: 650px) { .send-written { display: none; } .notice, .connect { flex-wrap: wrap; } }
</style>
