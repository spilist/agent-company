<script lang="ts">
  import { PageRelease } from '../page/release.svelte.ts';
  import './page.css';
  import { trackBrowserTimings } from '../shared/browserTimings.svelte.ts';
  import { KeyboardDock } from '../shared/keyboard.svelte.ts';
  import { setContext, onMount, tick, untrack } from 'svelte';
  import CompanySettings from '../page/CompanySettings.svelte'; import { EARLIER, SettingEdits } from '../page/settingEdits.svelte.ts'; import { loadLocalSettings, type AppSettings } from '../../../vendor/overlord/web/src/settings';
  import { snapshot } from '$app/navigation';
  import { attachViewportFit } from '../../../vendor/overlord/web/src/viewport';
  import { resolve } from '$app/paths';
  import Plots from '../board/Plots.svelte'; import Products from '../board/Products.svelte'; import { boardOf } from '../board/board.ts';
  import Records from '../board/Records.svelte';
  import Zoom from '../board/Zoom.svelte';
  import { restoreMenuFocus } from '../page/menu-focus.ts';
  import Notice from '../shared/Notice.svelte';
  import Sidebar from '../page/Sidebar.svelte';
  import RailPanel from '../worker/RailPanel.svelte';
  import { again, firstRead, recover, takes } from '../threads/compose.generated.ts';
  import QuestionCard from '../threads/QuestionCard.svelte'; import { chosen } from '../threads/answer-target.svelte.ts'; import { composing } from '../threads/drafts.svelte.ts';
  import Composer from '../threads/Composer.svelte';
  import Decisions from '../board/Decisions.svelte'; import DecisionPush from '../page/DecisionPush.svelte';
  import Goals from '../board/Goals.svelte';
  import Waiting from '../board/Waiting.svelte';
  import Links from '../page/Links.svelte'; import WorkSummary from '../board/WorkSummary.svelte'; import ResponsePerformance from '../page/ResponsePerformance.svelte';
  import RepositoryFiles from '../threads/RepositoryFiles.svelte';
  import { rememberOverlord } from '../page/theme.ts';
  import { applyChange, carry, stillBuilding, workspaceAccessKey, isFirst, type First, type Listing, type Workspace } from '../page/workspace.ts';
  import { asksOf, boardKeyOf, heldBy, nextThread, lacking, type Held, scopeOfPath, threadOfPath, type Intent } from '../threads/boardScope.ts'; import { wantedThreads } from '../threads/wants.svelte.ts';
  import { actorName, addressOf, keyOfTarget, placeOf, repositoryAddress, repositoryOf, segmentOf, targetKey, type Question, type Target, type Draft } from '../threads/threads.ts';
  import { isScreen, mergeScreen, screenHeaders } from '../threads/screenMerge.ts';
  import { pressed } from '../threads/outbox.ts'; import { isSetting, Sender, type Outcome } from '../threads/sender.svelte.ts';
  import { cachedRead, inside, narrow } from '../shared/basics.ts'; import { bySilence } from '../page/silence.ts'; import { updateFavicon } from '../page/favicon.ts';
  import { pushTargetMatches, pushTargetMessage } from '../page/pushTargets.ts';
  import { loadOverlordFonts } from '../page/fonts.ts';
  import Reader, { readerRoute } from '../threads/Reader.svelte';
  import { downloadWiki, publication } from '../threads/wikiLinks.ts'; import { identityReader } from '../page/identity.ts';
  import Delivery from '../delivery/Delivery.svelte'; import InputStatus from '../delivery/InputStatus.svelte'; import { messageDelivery, written as notSent } from '../delivery/input-status.ts';
  import ThreadPane from '../threads/ThreadPane.svelte'; import TerminalPanel from '../terminal/TerminalPanel.svelte'; import { terminals } from '../terminal/terminal.svelte.ts';
  const dock = setContext(KeyboardDock, new KeyboardDock(() => wide)); setContext('connected', () => connected);
  let data = $state.raw<Workspace | null>(null);
  // A phone at the company's own address first reads only its decisions and boards; what needs the full board asks for it once, and the first read is never drawn after it.
  const asks = asksOf(); let first = $state.raw<First | null>(null), asked = $state(false), firstTag = '', takeFirst = (next: First | null, known = '"changed"') => { first = next; firstTag = next ? known : ''; }, rooted = false, queued: { actor: string; run: () => void; from?: string; need?: string } | undefined, carried: { actor: string; thread: string; id: string }[] = []; // carried: decisions open in place on the first view, the last continued in its conversation when the board replaces the view; a control used outside them (not a notice), Back, Write, Send or another identity drops them
  let fullDecisions = $state<ReturnType<typeof Decisions>>();
  let unsure = $state(0); const shown = $derived<First | Workspace | null>(data ?? first);
  let receipt = $state<{ said: string; thread: string } | null>(null), restoring = $state(false);
  const needsRecovery = (seen: First) => recover(!!outbox.load(seen.actor) && pending?.input.command.operation !== 'answer' && !isSetting(pending?.input.command), composing(seen.actor), first?.actor === seen.actor);
  const firstWanted = (seen: First | null) => firstRead(narrow(), rooted && view !== 'links', !!seen?.written, !!seen && needsRecovery(seen), asked);
  let token = $state(''), accessKey = $state('');
  const quietLimit = 9; let connected = $state(true), quiet = 0, clockNow = $state(Date.now());
  const heard = () => { quiet = 0; connected = true; connectionError = ''; };
  let loaded = $state(false), error = $state(''), connectionError = $state(''), tag = '';
  let reading = $state<{ thread: string; id: string }>(), selected = $state(''); let zoomed = $state(''), repo = $state('');
  let view = $state<'boards' | 'recent' | 'links'>('boards');
  snapshot({ id: 'links', capture: () => view === 'links', restore: links => { if (links) view = 'links'; } });
  let sideMode = $state<'boards' | 'terminals'>('boards'), sideKey = $state(0); let fontsFrom = '';
  $effect(() => { const from = shown?.overlord; if (from && from !== fontsFrom) { fontsFrom = from; rememberOverlord(from); loadOverlordFonts(from); } });
  const waiting = $derived((shown?.decisions ?? []).length); $effect(() => { updateFavicon(waiting > 0); });
  let wide = $state(true); $effect(() => { const query = matchMedia('(min-width: 900px)'); const set = () => { if (wide !== query.matches) { dock.current?.flush(); } wide = query.matches; }; set(); query.addEventListener('change', set); return () => query.removeEventListener('change', set); });
  let collapsed = $state(false), menu = $state(false);
  let unanswered = $state(0), entering = $state(false), from: string | undefined, openFrom: string | undefined;
  const root = resolve('/');
  const release = new PageRelease(root, () => outbox.writing, () => !!terminals.current, () => view, () => shown?.actor);
  onMount(() => release.watch());
  let connection = 0;
  const readerNav = readerRoute(), readingPage = $derived(readerNav.active);
  let visited = (performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming | undefined)?.type !== 'navigate'; let landing = $state<string[] | null>(null), lost = $state(false), showCompany = $state(false), filesRepo = $state('');
  let needsLogin = $state(false), rejected = false, keyRefused = $state(false), observation: AbortController | undefined; let scope = $state(''), intent = $state.raw<Intent>(null), again503: ReturnType<typeof setTimeout> | undefined;
  let refreshing = false, placed = false, refreshAfterCommit = false, refreshEpoch = 0, staleReads = 0, filling = '', held: Held = {}, base: { tag: string; answer?: unknown } = { tag: 'none' };
  const wants = wantedThreads(thread => { if (!data || scope || thread === selected || !data.lacking?.has(thread)) return; if (!refreshing) void refresh(); else if (thread !== filling) refreshAfterCommit = true; });
  type RefreshKind = 'normal' | 'click' | 'confirm' | 'speculative'; let activeRefreshKind: RefreshKind | null = null, queuedPrepare = '', queuedConfirm = false, observedSpeculatively = $state(false);
  let targetLoading = $state(false), targetRefreshing = $state(false); const imageUrls = new Set<string>(), endpoint = `${root.replace(/\/$/, '')}/api`;
  const outbox = new Sender({ endpoint, written: notSent, get token() { return token; }, get epoch() { return connection; }, get up() { return connected; },
    get shown() { return shown; }, get board() { return data; }, get first() { return !!first; }, get thread() { return selected; } }, act, () => refresh('confirm'));
  const pending = $derived(outbox.pending), blocked = $derived(outbox.blocked);
  const selectedThread = $derived(data?.threads.find(t => t.id === selected));
  const conversationAvailable = $derived(!!selectedThread && !readingPage && !filesRepo && !showCompany && !terminals.current && !(menu && !wide) && !targetLoading && !needsLogin);
  const attentionCount = $derived(waiting + (shown?.threads.filter(t => t.status.also_needs_me).length ?? 0));
  const place = $derived(selectedThread && data ? [placeOf(data, selectedThread), selectedThread.id] : zoomed ? [zoomed] : []);
  const address = $derived(!data ? root : place.length ? addressOf(data, root, place[0], place[1]) : repo ? repositoryAddress(root, repo) : root);
  let typed = 0; const boardPage = () => selected ? undefined : `${typed}:${view}:${address}:${location.href}`;
  const showNotice = $derived(error || (!connected && connectionError) || (pending && !pending.committed && `${pending.actor}:${pending.input.key}` !== outbox.active));
  const covered = $derived(!wide && (!!selectedThread || !!filesRepo || menu)); let drawn = $state(release.resuming ? scopeOfPath(here()) : ''); $effect(() => { if (!covered && zoomed) drawn = zoomed; });
  $effect(() => { if (dock.current && (needsLogin || (covered && !dock.pane))) { const { flush } = dock.current; flush(); dock.release(flush); } });
  $effect(() => dock.measureBoard());
  const recovery = $derived(showNotice && !needsLogin && selectedThread && pending && !pending.committed);
  const zoomedBoard = $derived(data?.boards.list.find(b => b.key === zoomed)), repository = $derived(data?.repositories.find(r => r.slug === repo));
  const main = $derived(data?.commissions.find(c => c.role === 'main' && !c.revoked_at));
  async function act(outcome: Outcome) {
    if (outcome.kind === 'writing') carried = [];
    else if (outcome.kind === 'gathering') { carried = []; from = boardPage(); if (first) { receipt = null; observation?.abort(); } }
    else if (outcome.kind === 'leaving') { error = ''; openFrom = outcome.alone && from === boardPage() ? from : undefined; }
    else if (outcome.kind === 'problem') { if (outcome.unconfirmed && first) restoring = needsRecovery(first); error = outcome.detail; }
    else if (outcome.kind === 'settled') release.settled(outcome.saved);
    else {
      const { command: { operation, body, question }, thread, current, observed } = outcome, setting = isSetting(outcome.command), chosen = operation === 'answer' && !selected;
      if (operation === 'answer') { asks.settled(String(question)); if (first) takeFirst(asks.drawn(first, false)); }
      if (data && current && thread && operation === 'discuss' && openFrom && openFrom === boardPage()) selected = thread;
      if (!observed) { if (current) refreshAfterCommit = true; return; }
      receipt = setting || !thread ? null : { said: chosen ? `Answer recorded: “${body}”` : 'Request received.', thread };
      if (chosen) { carried = carried.filter(c => c.id !== question); scrollToStart(); }
      if (setting) void refresh('confirm');
    }
  }
  async function refresh(kind: RefreshKind = 'normal') {
    if (!token || (first && outbox.sending)) return;
    if (refreshing) { if (kind === 'confirm') { queuedConfirm = true; refreshAfterCommit = true; } return; }
    if (queuedConfirm && kind !== 'click') { kind = 'confirm'; queuedConfirm = false; }
    const speculative = kind === 'speculative';
    const epoch = ++refreshEpoch;
    const gone = outbox.elsewhere(); if (first && !data && (gone || needsRecovery(first))) restoring = true;
    refreshing = true; refreshAfterCommit = false; activeRefreshKind = kind;
    const wanted = intent, scoping = restoring || gone ? '' : wanted?.kind === 'scope' ? wanted.key : !wanted && data && scope ? scope : '', whole = !!gone || wanted?.kind === 'whole';
    const sent = token, firstOnly = !scoping && !whole && !data && firstWanted(first), known = firstOnly ? first && firstTag : !!data && scope === scoping && !gone && tag;
    const mark = outbox.mark(), controller = new AbortController(), silence = bySilence(); observation = controller; const later = (wait: number) => { quiet = 0; clearTimeout(again503); again503 = setTimeout(() => void refresh(), wait); };
    try {
      const settling = String(gone?.input.command.thread ?? ''), next = (from: Workspace | null) => settling || nextThread(from, held, selected || (landing && threadOfPath(landing)) || '', scoping ? [] : wants.keys(), new URLSearchParams(readingPage ? location.search : '')); let active = wanted?.kind === 'scope' && (wanted.thread || scope !== scoping) ? wanted.thread ?? '' : next(data); filling = active;
      const headers = { 'AC-View': firstOnly ? 'first' : 'board', Authorization: `Bearer ${sent}`, ...(known ? { 'If-None-Match': known } : {}), 'AC-Wait': 'bounded', ...(firstOnly ? {} : { 'AC-Base': base.tag, ...screenHeaders(scope === scoping ? data : null, active) }), ...(scoping ? { 'AC-Scope': scoping } : {}) };
      const response = await fetch(`${endpoint}/state`, { headers, signal: AbortSignal.any([controller.signal, silence.signal]) });
      // An answer to a key no longer in use belongs to nobody on this page.
      if (controller.signal.aborted || token !== sent || epoch !== refreshEpoch) return;
      if (response.status === 401) { rejected = keyRefused = true; clearAccess(); }
      const wait = response.status === 503 ? await stillBuilding(response) : null; if (wait !== null && (controller.signal.aborted || token !== sent || epoch !== refreshEpoch)) return;
      if (wait !== null) return later(wait);
      const unchanged = response.status === 304 && (firstOnly ? first : scoping ? scope === scoping && data : data);
      if (!response.ok && !unchanged) throw new Error(response.status === 401 ? 'The access key was not accepted.' : `Workspace unavailable (${response.status}).`);
      const body = unchanged || await silence.json(response), answer: First | Workspace = body?.change ? applyChange(base.answer, body.change) as Workspace : body;
      if (controller.signal.aborted || token !== sent || epoch !== refreshEpoch) return; if (!firstOnly && !unchanged) base = { tag: response.headers.get('AC-Base') ?? 'none', answer }; keyRefused = false; if (response.headers.get('AC-Stale') !== '1') staleReads = 0; else if (!staleReads++) refreshAfterCommit = true; else { clearTimeout(again503); again503 = setTimeout(() => void refresh(), 1000); }
      if (firstOnly) { // Drafts, a saved submission or kept text of this identity need the full board from now on, as does an answer that is not a first view.
        if (isFirst(answer) && (answer.written || needsRecovery(answer))) restoring = true;
        if (!isFirst(answer) || !firstWanted(answer)) asked = true;
        if (!isFirst(answer) || !takes(true, firstWanted(answer), !!data)) return;
        if (answer.actor !== first?.actor) { ++connection; queued = undefined; carried = []; receipt = null; outbox.clear(); }
        const drawn = asks.drawn(answer, outbox.latest(mark, response.headers.get('AC-Stale') === '1')); takeFirst(drawn, drawn === answer ? response.headers.get('ETag') ?? '' : undefined); unsure = staleReads ? unsure || Date.now() : 0; outbox.proven ||= outbox.latest(mark, !!staleReads); restoring = false; needsLogin = entering = false; heard(); return;
      }
      if (isFirst(answer)) throw new Error('Expected the full board.');
      if (wanted?.kind === 'scope' && intent !== wanted) return;
      const screen = isScreen(answer), scoped = !!scoping && (!!unchanged || answer.scope === scoping);
      const fresh = !data || answer.actor !== data.actor || (scoped && scope !== scoping);
      const read = unchanged ? data! : screen && !fresh ? mergeScreen(data!, answer) : { ...answer }, stale = response.headers.get('AC-Stale') === '1', latest = outbox.latest(mark, stale), snapshot = scoped && latest ? read : asks.drawn(read, latest);
      const changedActor = snapshot.actor !== shown?.actor;
      if (changedActor) { takeFirst(null); carried = []; queued = undefined; receipt = null; }
      if (needsLogin || changedActor) { ++connection; outbox.become(snapshot.actor, changedActor); }
      else if (first) outbox.recall(snapshot.actor);
      const taken = outbox.take(snapshot, mark, { stale, unchanged: !!unchanged }); if (taken.again) refreshAfterCommit = true;
      if (!data) placed = false;
      restoring = false; observedSpeculatively = speculative; if (!unchanged) { held = heldBy(fresh ? {} : held, answer, screen, active); snapshot.lacking = lacking(held, snapshot); } data = snapshot; tag = taken.tagged ? response.headers.get('ETag') ?? '' : ''; needsLogin = entering = false; heard(); if (scoped) { scope = scoping; if (latest) { const known = asks.drawn(carry(first, snapshot, active), true); if (first) takeFirst(known); } } else { scope = ''; takeFirst(null); } if (intent === wanted) intent = null; if (!placed && (scoped || next(snapshot) === active)) { placed = true; release.restore(snapshot.actor, v => view = v); }
      if (gone && outbox.pending === gone && !stale && !snapshot.screen_pending && (snapshot.own_messages || !snapshot.lacking?.has(settling))) outbox.settleElsewhere(gone); if (landing && lands(landing)) { const at = landing; landing = null; arrive(at); } targetLoading = false; if (screen && (snapshot.screen_pending || (!scoped && next(snapshot) !== active))) refreshAfterCommit = true;
      const due = queued && (!scoped || queued.need === scoping); const kept = scoped ? undefined : carried.at(-1); if (!scoped) carried = []; if (queued && due) { const { actor, run } = queued; queued = undefined; if (actor === snapshot.actor) { if (scoped) run(); else void tick().then(run); } } else if (!queued && kept?.actor === snapshot.actor && view === 'boards' && !(menu && !wide) && !inlinePanel && !terminals.current && !showCompany) void tick().then(() => open(kept.thread, kept.id));
      if (scoped) void tick().then(() => { if (scope && !place.length && !lost && !landing && !intent) leaveScope(); });
    } catch (cause) {
      if (controller.signal.aborted || epoch !== refreshEpoch) return;
      if (!speculative || rejected) {
        if (rejected || quiet >= quietLimit) connected = targetLoading = false;
        else if (!connectionError && (targetLoading || targetRefreshing)) refreshAfterCommit = true;
        connectionError = cause instanceof Error ? cause.message : String(cause); }
    } finally { silence.done(); // The first call waits for the full board it led to, so nothing asks for a key meanwhile.
      if (refreshEpoch === epoch) { refreshing = false; activeRefreshKind = null;
        if (queuedConfirm) { queuedConfirm = false; void refresh('confirm'); }
        else if (refreshAfterCommit) void refresh(kind);
        else { targetRefreshing = false; if (again(firstOnly, !data && firstWanted(first)) || (!!token && token !== sent)) await refresh(kind); }
        drainPreparedPush(); } }
    if (rejected) { rejected = false; ++connection; restoring = false; takeFirst(null); queued = undefined; carried = []; asked = false; await identify(); }
  }
  const identify = identityReader(endpoint, () => connection, async answer => {
    if (token) return;
    unanswered = answer === 'unanswered' ? unanswered + 1 : 0;
    if (unanswered && !needsLogin && !entering && keyRefused) connectionError = 'The access key was not accepted. The workspace has not answered yet.';
    if (typeof answer === 'object') { token = answer.credential; await connect(); } else if (answer === 'refused') { needsLogin = true; targetLoading = false; }
  });
  function reconnect(kind: RefreshKind = 'confirm') { if (token) void refresh(kind); else if (!needsLogin) void identify(); }
  async function connect() { error = ''; sessionStorage.setItem(workspaceAccessKey, token); await refresh(); }
  function clearAccess() {
    token = ''; tag = ''; base = { tag: 'none' }; sessionStorage.removeItem(workspaceAccessKey);
    if (data) data = readingPage ? null : { ...data, comment_cursors: {}, amendment_cursors: {} };
  }
  async function disconnect() {
    ++connection; observation?.abort(); connected = false; needsLogin = true; showCompany = false; takeFirst(null); queued = undefined; asked = false;
    clearAccess();
  }
  async function saveSetting(command: Record<string, unknown>) {
    if (outbox.sending || blocked) return 'The board is not connected or is still sending.';
    if (outbox.unconfirmed()) return EARLIER;
    if (await answerHere(command)) return '';
    const text = error; error = ''; return text || 'The board gave no reason.';
  }
  const unsettled = $derived(!!outbox.unsettled && !outbox.busy), editsBy = new Map<string, SettingEdits>(), editsOf = (actor: string) => editsBy.get(actor) ?? editsBy.set(actor, new SettingEdits(() => outbox.proven, () => unsettled, saveSetting, text => { if (!showCompany) error = text; })).get(actor)!;
  const edits = $derived(shown && editsOf(shown.actor)); $effect(() => edits?.landed()); let appSettings = $state<AppSettings>(loadLocalSettings()); const openSettings = () => { drop(); dismissPanel(); showCompany = true; };
  async function download(id: string, title: string) {
    try { await downloadWiki(endpoint, token, id, title); }
    catch (cause) { error = cause instanceof Error ? cause.message : String(cause); }
  }
  const loadImage = cachedRead(id => `${endpoint}/images/${encodeURIComponent(id)}`, () => token, 'Attached image unavailable', async response => { const url = URL.createObjectURL(await response.blob()); imageUrls.add(url); return url; });
  const loadEvidence = cachedRead(id => `${endpoint}/evidence/${id.split('/').map(encodeURIComponent).join('/')}`, () => token, 'Evidence unavailable', async response => { const html = (await response.json()).evidence_html; if (typeof html !== 'string') throw new Error('Evidence unavailable'); return html as string; });
  const upload = (file: File) => release.upload(file, endpoint, token);
  function open(id: string, decision?: string, again = false) {
    if (scope && data && !data.threads.some(t => t.id === id)) { if (again) return; const key = boardKeyOf(data, id) || (first && boardKeyOf(first, id)) || 'other';
      queued = { actor: data.actor, run: () => { open(id, decision, true); if (data?.threads.some(t => t.id === id)) { zoomed = key; repo = repositoryOf(data, key); } }, need: key }; intent = { kind: 'scope', key, thread: id }; supersede(); return; }
    if (!decision && selected === id && new URLSearchParams(location.search).has('decision')) history.pushState(history.state, '', address);
    drop(); dismissPanel(); terminals.leave(); reading = decision ? { thread: id, id: decision } : undefined; selected = id; menu = false; if (data && !readingPage && !(scope && data.comment_cursors?.[id])) { refreshAfterCommit = true; void refresh(); }
  }
  function openPushTarget() {
    if (!token || readingPage) return; queuedPrepare = '';
    if (shown && !needsLogin && !targetLoading) targetRefreshing = true; else targetLoading = true;
    observation?.abort(); refreshing = false; activeRefreshKind = null; void refresh('click');
  }
  function preparePushTarget(href: string) {
    if (!token || readingPage || !shown || needsLogin || targetLoading) return;
    if (activeRefreshKind === 'click' || activeRefreshKind === 'confirm') { queuedPrepare = href; return; }
    queuedPrepare = ''; observation?.abort(); refreshing = false; activeRefreshKind = null; void refresh('speculative');
  }
  function drainPreparedPush() {
    if (!queuedPrepare || refreshing) return; const href = queuedPrepare; queuedPrepare = '';
    if (!token || readingPage || !shown || needsLogin || targetLoading) return;
    let target: URL; try { target = new URL(href, location.origin); } catch { return; }
    if (!pushTargetMatches(target, root, location.origin, location.pathname, address)) return;
    observation?.abort(); refreshing = false; void refresh('speculative');
  }
  /** Runs what needs the full board: at once when it is here, otherwise once it is read, for the same identity. */ function need(action?: () => void, keep = false, target = '', thread?: string) {
    if (action) landing = null; if (data && (!scope || (!!target && scope === target && (!thread || data.threads.some(t => t.id === thread))))) { if (intent && intent.kind !== 'whole') { intent = null; queued = undefined; if (refreshing) { observation?.abort(); refreshing = false; } } return action?.(); } const actor = (data ?? first)?.actor; if (action && !actor) return; if (!target) asked = true; if (!keep) carried = [];
    if (action && actor) queued = { actor, run: action, need: target || undefined }; else if (queued?.need !== (target || undefined)) queued = undefined; if (landing && !landing.length) landing = null;
    intent = target ? { kind: 'scope', key: target, thread } : data ? { kind: 'whole' } : null; supersede();
  }
  function drop() { landing = null; queued = undefined; if (!data && first && location.pathname !== root) history.replaceState(history.state, '', root); if (intent?.kind !== 'scope') return; intent = null; if (refreshing) { observation?.abort(); refreshing = false; } }
  function writing(e: Event) { if (keying || (e.target instanceof Element && !e.target.matches('input, textarea, select'))) return; if (e.type !== 'focusin') typed++; carried = []; if (!queued && !landing?.length) return; if (!data && location.pathname !== root) history.pushState(history.state, '', root); drop(); }
  const lands = (parts: string[]) => !scope || (!intent && scopeOfPath(parts) === scope);
  function supersede() { if (refreshing) { observation?.abort(); refreshing = false; } void refresh(); }
  const scopeFor = (key: string) => narrow() && !(data && !scope) ? key : ''; function openThere(id: string, decision?: string) { const key = shown ? scopeFor(boardKeyOf(shown, id) || 'other') : ''; need(() => open(id, decision), false, key, id); }
  const zoomThere = (key: string) => need(() => zoomTo(key), false, key ? scopeFor(key) : ''), visitThere = (destination: Target) => need(() => visit(destination), false, shown ? scopeFor(keyOfTarget(shown, destination)) : '');
  function leaveScope() { const waited = intent?.kind === 'scope'; drop(); if (!scope) { if (waited) supersede(); return; } if (first) { unsure = Date.now(); staleReads = 0; } data = null; scope = ''; tag = ''; intent = null; rooted = true; if (location.pathname !== root || location.search) history.pushState({ ...history.state, terminal: undefined, terminalList: undefined }, '', root); supersede(); }
  const loadedBoard = $derived(!!data), spans = $derived(view === 'links'); function wholeNow() { if ((!data || scope) && (data ? intent?.kind !== 'whole' : !asked || !refreshing || !!intent)) need(); } $effect(() => { if ((readingPage ? token : spans) && loadedBoard) untrack(wholeNow); }); $effect(() => { if (readingPage && readerNav.at) untrack(() => void refresh()); });
  let recentFailed = $state(false); $effect(() => { if (view === 'recent' && data && !data.recent) untrack(() => void fetch(`${endpoint}/state`, { headers: { 'AC-View': 'first', Authorization: `Bearer ${token}` } }).then(response => response.json()).then((answer: First) => { recentFailed = !answer.recent; if (data && !data.recent && answer.recent && answer.actor === data.actor) data = { ...data, recent: answer.recent }; }).catch(() => { recentFailed = true; })); });
  const gate = <A extends unknown[]>(action: (...args: A) => void) => (...args: A) => need(() => action(...args)); async function answerHere(command: Record<string, unknown>) { if (outbox.sending || blocked) return false; receipt = null; observation?.abort(); return outbox.sendOne(command); }
  $effect(() => { if ((wide || spans) && first && !data) untrack(() => view === 'boards' ? need(undefined, true) : wholeNow()); });
  const readings = new Map<string, { id: string }>(), readingOf = (id: string) => readings.get(id) ?? readings.set(id, { id }).get(id)!; // A card read first opens once at its grounds, like a conversation opened at a decision.
  let inlinePanel = $state(false); $effect(() => { if (!shown?.overlord && shown?.actor !== 'commander' && !shown?.seat?.machines) inlinePanel = false; });
  function dismissPanel() { inlinePanel = false; }
  function togglePanel() { if (!inlinePanel) drop(); inlinePanel = !inlinePanel; }
  const toggleSide = () => { dismissPanel(); if (wide) collapsed = !collapsed; else menu = !menu; };
  function close() {
    const old = selected; drop(); selected = '';
    dismissPanel();
    if (scope && !zoomed) { leaveScope(); return; }
    requestAnimationFrame(() => document.querySelector<HTMLButtonElement>(`[data-thread="${CSS.escape(old)}"] .note-content`)?.focus({ preventScroll: true }));
  }
  function scrollToStart() { dismissPanel(); terminals.leave(); document.querySelector('.stage')?.scrollTo(0, 0); }
  function zoomTo(key: string) { if (scope && key !== scope) { if (key) zoomThere(key); else { selected = ''; zoomed = ''; leaveScope(); } return; } drop(); zoomed = key; selected = ''; menu = false; if (!key) repo = ''; if (key) { repo = repositoryOf(data!, key); view = view === 'links' ? 'boards' : view; } scrollToStart(); }
  function enter(slug: string) { if (scope) { need(() => enter(slug)); return; } repo = slug; zoomed = ''; selected = ''; menu = false; view = 'boards'; scrollToStart(); }
  function company() { repo = ''; zoomed = ''; selected = ''; menu = false; scrollToStart(); leaveScope(); }
  function goHome() { company(); view = 'boards'; sideMode = 'boards'; lost = false; ++sideKey; } Object.assign(terminals, { prepare: () => { drop(); dismissPanel(); menu = false; }, list: () => { dismissPanel(); sideMode = 'terminals'; if (wide) collapsed = false; else menu = true; }, unlist: () => { const open = menu; menu = false; return open; }, drawer: () => !wide });
  $effect(() => { if (shown && !shown.overlord) { if (sideMode !== 'boards') sideMode = 'boards'; terminals.current = null; } });
  function visit(destination: Target) { zoomTo(keyOfTarget(data!, destination)); }
  function here() { return location.pathname.slice(root.length).split('/').filter(Boolean).map(decodeURIComponent); }
  function arrive(parts: string[]) {
    dismissPanel();
    const known = segmentOf(data!, parts[0]) === 'repository';
    const [slug, board, id] = known ? parts : ['', ...parts];
    const query = new URLSearchParams(location.search), asked = query.get('decision');
    const thread = id ? data!.threads.find(t => t.id === id) : undefined, decision = asked && (!visited || !thread || [null, asked].includes(chosen(thread.id))) ? asked : null;
    const found = !!board && data!.boards.list.some(b => b.key === board && (!slug || b.repository === slug));
    lost = id ? !thread : !!board && !found;
    if (thread) { open(thread.id, decision ?? undefined); zoomed = placeOf(data!, thread); repo = repositoryOf(data!, zoomed); }
    else { selected = ''; zoomed = !id && found ? board : ''; repo = found ? repositoryOf(data!, board) : slug; }
    if (!lost) history.replaceState(history.state, '', decision ? `${address}?decision=${encodeURIComponent(decision)}` : thread && query.has('conversation') ? address + '?conversation' : address);
    if (decision && !thread) tick().then(() => document.querySelector(`[data-decision="${CSS.escape(decision)}"]`)?.scrollIntoView({ block: 'start' }));
  }
  const keying = $derived(needsLogin || (entering && !token)); const opening = $derived(!shown && !keying && !(readingPage && token));
  const home = $derived(!!data && (!scope || !!zoomedBoard)), tapWaits = $derived(!!shown && !keying && !targetLoading && !restoring && connected && (!!intent || !!landing?.length || (asked && !data)));
  const timings = trackBrowserTimings(() => shown?.actor, () => keying);
  onMount(() => {
    token = sessionStorage.getItem(workspaceAccessKey) ?? '';
    if (!readingPage) { landing = here(); if (landing.length) targetLoading = true; const key = landing.length && narrow() ? scopeOfPath(landing) : ''; if (key) intent = { kind: 'scope', key, thread: threadOfPath(landing) || undefined }; if (new URLSearchParams(location.search).has('links')) view = 'links'; } rooted = !readingPage && !here().length && !location.search && !release.resuming;
    const stopTiming = timings.start(rooted);
    try { collapsed = localStorage.getItem('ac.side') === 'collapsed'; } catch { /* @recovery Disposable view state never changes sources or authority. */ }
    loaded = true; reconnect('normal');
    const wake = () => { if (!document.hidden) reconnect('normal'); };
    const timer = setInterval(wake, 3000), clock = setInterval(() => { clockNow = Date.now(); quiet = document.hidden ? 0 : quiet + 1; }, 1000), seen = () => { quiet = 0; wake(); };
    const back = () => { if (readerNav.popped() || terminals.popped()) return; queued = undefined; carried = []; if (!readingPage) { visited = true; landing = here(); if ((scope || intent?.kind === 'scope') && !landing.length && !location.search) { landing = null; selected = ''; zoomed = ''; leaveScope(); } else if (landing.length || location.search) need(undefined, false, scopeFor(scopeOfPath(landing)), threadOfPath(landing) || undefined); } };
    const pushed = (event: MessageEvent) => {
      const message = pushTargetMessage(event); if (!message) return;
      const matches = !!token && !needsLogin && !readingPage && pushTargetMatches(message.target, root, location.origin, location.pathname, address);
      if (matches) { if (message.type === 'ac-push-open') openPushTarget(); else if (message.type === 'ac-push-prepare') preparePushTarget(message.target.href); }
      event.ports[0]?.postMessage(matches);
    };
    if (navigator.serviceWorker?.addEventListener) navigator.serviceWorker.addEventListener('message', pushed);
    window.addEventListener('online', wake); document.addEventListener('visibilitychange', seen); window.addEventListener('popstate', back); window.addEventListener('notice-input', writing);
    return () => { stopTiming(); observation?.abort(); clearTimeout(again503); clearInterval(timer); clearInterval(clock); if (navigator.serviceWorker?.removeEventListener) navigator.serviceWorker.removeEventListener('message', pushed); window.removeEventListener('online', wake); window.removeEventListener('popstate', back); window.removeEventListener('notice-input', writing); document.removeEventListener('visibilitychange', seen); for (const url of imageUrls) URL.revokeObjectURL(url); };
  });
  $effect(() => { if (loaded) { try { localStorage.setItem('ac.side', collapsed ? 'collapsed' : 'open'); } catch { /* @recovery Disposable view state. */ } } });
  $effect(() => { if (data && landing && lands(landing)) { const at = landing; landing = null; arrive(at); } else if (scope && zoomed && zoomed !== scope && !intent) need(undefined, false, zoomed, selected || undefined); });
  $effect(() => {
    if (readingPage || !data || landing || address === location.pathname || (lost && !place.length)) return;
    lost = false; history[terminals.left() || (place[1] && here().at(-1) === place[1]) ? 'replaceState' : 'pushState']({ ...history.state, terminal: undefined, terminalList: undefined }, '', address);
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
{#snippet statusNotice()}
  {#if pending}
    <Notice id="workspace-pending" tag="div" class={`notice${recovery ? ' recovery' : ''}`}>
      <p>{pending.committed ? 'Message saved; waiting for the workspace to update.' : ['comment', 'discuss'].includes(String(pending.input.command.operation)) ? 'A message has no confirmed receipt. Your original input is saved.' : 'This change is not confirmed saved. Your input is kept; retry to make sure it went in.'}</p>
      {#if !pending.committed}<button type="button" disabled={outbox.busy || !connected} onclick={() => void outbox.retry()}>Retry saved submission</button>{/if}
      {#if !connected && (token || !needsLogin) && (shown || (token && !keying))}<button type="button" onclick={() => reconnect()}>Reconnect</button>{/if}{@render keyOffer()}
    </Notice>
  {:else if !connected && (shown || (token && !needsLogin))}
    <Notice id="workspace-disconnected" tag="div" class={`notice${recovery ? ' recovery' : ''}`}>
      <p>{shown ? 'Disconnected · showing last observation. ' : ''}{error || connectionError}</p>
      {#if token || !needsLogin}<button type="button" onclick={() => reconnect()}>Reconnect</button>{/if}{@render keyOffer()}
      {#if error}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}
    </Notice>
  {:else}
    <Notice id="workspace-error" tag="div" class={`notice${recovery ? ' recovery' : ''}`}>
      <p>{error || connectionError}</p>
      {#if error}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}
    </Notice>
  {/if}
{/snippet}
{#snippet keyOffer()}{#if unanswered >= (keyRefused ? 1 : 5) && !token && !keying}<button type="button" onclick={() => entering = true}>Enter an access key</button>{/if}{/snippet}
{#snippet targetSkeleton()}
  <main class="stage target-stage"><Notice id="workspace-target-loading" tag="div" class="target-skeleton">
      <span class="target-skeleton-label">{unanswered || connectionError ? 'Connecting to the workspace…' : targetLoading ? 'Updating the conversation…' : 'Opening workspace…'}</span>{@render keyOffer()}
      <span class="sk-line sk-title" aria-hidden="true"></span>
      <span class="sk-card" aria-hidden="true"><span class="sk-line"></span><span class="sk-line sk-short"></span></span>
      <span class="sk-card" aria-hidden="true"><span class="sk-line"></span><span class="sk-line"></span><span class="sk-line sk-short"></span></span>
      <span class="sk-card" aria-hidden="true"><span class="sk-line"></span><span class="sk-line sk-short"></span></span>
    </Notice></main>
{/snippet}
<svelte:window onfocusin={writing} oninput={writing} onclickcapture={e => { readerNav.take(e, root, !!data); const at = e.target instanceof Element ? e.target : null, card = at?.closest('[data-decision]')?.getAttribute('data-decision') ?? undefined; if (!card && (!at?.closest('a, button, input, textarea, select, summary, label, [role="button"]') || at.closest('.notice'))) return; if (queued && (queued.from ? queued.from !== card : !!card && intent?.kind === 'scope')) drop(); const hit = carried.find(c => c.id === card); carried = hit ? [...carried.filter(c => c !== hit), hit] : card ? carried : []; }} onkeydown={e => {
  if (e.defaultPrevented) return;
  if (e.key === 'Escape' && inlinePanel) { e.preventDefault(); dismissPanel(); return; }
  if (readingPage) return;
  if (e.key === 'Escape' && showCompany) { showCompany = false; return; }
  if (e.key === 'Escape' && terminals.current) { terminals.close(); return; }
  if (e.key === 'Escape') { close(); menu = false; }
  if (pressed(e) === 'send') { e.preventDefault(); void outbox.sendAll(); }
}} />
<div class="shell" class:withPanel={inlinePanel}>
  <div class="top">{#if restoring}<Notice id="workspace-restoring" tag="div" class="notice update">Loading the full board to recover saved drafts or check delivery.</Notice>{/if}{#if release.ready && !terminals.current}<Notice id="workspace-new-version" tag="div" class="notice update">New version ready</Notice>{/if}{#if shown && !keying && !showCompany && showNotice && !recovery}{@render statusNotice()}{/if}{#if shown && !keying}<RailPanel data={shown} full={data?.scope ? undefined : data ?? undefined} {root} {token} open={gate(open)} active={inlinePanel} whole={() => need()} />{/if}</div>
  {#if keying}
    <main class="welcome"><h1>Connect to the workspace</h1><p class="welcome-copy">{needsLogin ? 'Enter your access key to open the shared workspace.' : 'The workspace has not answered yet. It still opens by itself once it recognizes you.'}</p><form class="connect" onsubmit={e => { e.preventDefault(); token = accessKey; accessKey = ''; if (readingPage) needsLogin = false; void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={accessKey} disabled={!loaded} required /></label><button class="primary" disabled={!loaded}>Connect</button></form></main>
  {/if}
  {#snippet alerts(list: Listing, pending: boolean)}{#if connected && !showCompany && list.actor === 'commander'}<DecisionPush {endpoint} {token} {root} data={list} {pending} />{/if}{/snippet}
  {#snippet readOnly(question: Question)}<QuestionCard {root} data={shown!} {question} reading={readingOf(question.id)} disabled={blocked} choose={body => answerHere({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body })} visit={visitThere} {loadImage} {loadEvidence} answer={() => { openThere(question.thread, question.id); if (queued) queued.from = question.id; }} />{/snippet}
  {#if opening || (targetLoading && !readingPage && !keying)}{@render targetSkeleton()}{/if}
  {#if readingPage}
    {#if token && !keying}
      {#key token}<main class="stage reader-stage"><Reader route={readerNav} origin={readerNav.embedded ? (readerNav.source ?? (filesRepo ? 'Files' : view === 'links' ? 'Links' : 'Back')) : undefined} {root} {data} {token} boardFailed={!connected} {download} {loadImage} disabled={blocked} /></main>{/key}
    {/if}
  {/if}{#if shown && (!readingPage || readerNav.embedded)}
    {#key shown.actor}
    <div hidden={keying || readingPage || targetLoading} inert={targetLoading} class="frame" style:--board-dock={dock.boardHeight + 'px'} class:collapsed class:railVisible={!!shown.overlord || shown.actor === 'commander' || !!shown.seat?.machines}>
    {#key sideKey}<Sidebar {recentFailed} whole={wholeNow} disclosure={{ active: inlinePanel, toggle: togglePanel }} data={shown} {root} {token} {wide} {zoomed} {view} {collapsed} {menu} companyInfo={openSettings} setView={v => { const go = () => { if (v === 'boards') drop(); dismissPanel(); view = v; if (v === 'links') { selected = ''; scrollToStart(); } }; if (v === 'links') need(go); else { drop(); go(); } }} toggle={toggleSide} zoomTo={zoomThere} open={openThere} mode={sideMode} setMode={m => { if (m === 'terminals') drop(); dismissPanel(); sideMode = m; }} home={goHome} />{/key}
    <div class="board-stack" class:reading={!!selectedThread} inert={covered || !!terminals.current}><main class="workspace stage">
      {#if lost}<Notice id="workspace-not-found" tag="p" class="scope">Not found: this address names no conversation or board here. <button onclick={() => { lost = false; if (scope) company(); }}>Go to the boards</button></Notice>{/if}
      {#if !data || !home}{#if first}<Notice id="workspace-first-read" tag="p" class="scope first-read">{asked ? (!connected ? `The full board could not be read: ${connectionError}` : 'Loading the full board…') : ''}{#if receipt && !asked}<span class="receipt"><span>{receipt.said}</span> <button type="button" onclick={() => openThere(receipt!.thread)}>Open it ↗</button></span>{/if}<button type="button" disabled={asked} onclick={() => need()}>Open goals and conversations</button>{#if unsure && clockNow - unsure >= 1000 && !asked}<span class="updating" aria-live="off">Updating…</span>{/if}</Notice>
        <Decisions loadHistory={gate(() => fullDecisions?.showHistory())} data={first} {root} open={openThere} visit={visitThere} enter={gate(enter)} push={alerts} grounds={readOnly} follow={(question, on) => { carried = carried.filter(c => c.id !== question.id); if (!on && queued?.from === question.id) drop(); if (on && first) { queued = undefined; carried.push({ actor: first.actor, thread: question.thread, id: question.id }); } }} /><WorkSummary data={first} {root} open={openThere} zoom={zoomThere} settings={openSettings} /><Goals data={first} {root} open={openThere} zoom={zoomThere} enter={gate(enter)} /><Records data={first} {root} open={openThere} />{/if}
      {:else if view === 'links'}
        <Links read={readerNav.open} {data} {root} zoom={zoomTo} />
      {:else if scope && zoomed !== scope}<h1>{zoomedBoard?.title}</h1><p class="muted">Loading this board…</p>{:else}
        {#if repo && repository?.checkout && data.actor === 'commander'}<button type="button" class="files" onclick={() => { drop(); filesRepo = repo; }}>Files</button>{/if}
        {#if !zoomedBoard}
          {#if repo}<div class="repo-heading"><a href={root} onclick={e => inside(e, company)}>Company</a><span aria-hidden="true">/</span><h1>{repo}</h1></div>{/if}
          <Decisions bind:this={fullDecisions} fresh={wholeNow} archive={data} {data} {root} {open} {visit} {enter} repository={repo} push={repo ? undefined : alerts} />
          <WorkSummary {data} {root} {open} zoom={zoomTo} {repo} settings={openSettings} /><Goals {data} {root} {open} zoom={zoomTo} {enter} {repo} />
          <Waiting {data} {root} {open} zoom={zoomTo} {repo} />
          {#if !repo || repository}<Products {repo} {data} {root} {open} zoom={zoomTo} {enter} />{/if}
          {#if repo && !repository}<Notice id="workspace-repo-not-found" tag="p" class="scope">Not found: no repository is called {repo}. <button onclick={company}>Go to the company</button></Notice>{/if}
          <Records {data} {root} {open} />
          <Plots {data} {root} {open} zoom={zoomTo} {repo} />
        {:else if !covered || drawn === zoomed}
          <Zoom {data} {root} board={zoomedBoard} up={() => { if (repo && !scope) enter(repo); else company(); }} {selected} {open} {outbox} {connected} {pending} busy={outbox.busy} />
        {/if}
      {/if}
      {#if shown.actor === 'commander'}<ResponsePerformance {endpoint} {token} />{/if}</main>
      {#if view !== 'links' && (!scope || zoomed === scope)}{@const board = data && zoomedBoard && boardOf(data, zoomed)}
        {#key board ? targetKey(board.target) : 'main'}<Composer context={board ? `board.${targetKey(board.target)}` : 'board.main'} thread={null} target={board?.target ?? { kind: 'main' }} {outbox} {upload} {loadImage} label={board ? 'New post-it' : 'New request'} placeholder={board ? 'New post-it…' : 'Request…'} />{/key}
      {/if}</div>
    {#if filesRepo && data?.actor === 'commander'}<RepositoryFiles read={readerNav.open} {root} repo={filesRepo} {token} changes={data.files ?? undefined} onclose={() => filesRepo = ''} />{/if}{#if terminals.current && shown.overlord}<TerminalPanel page={shown.overlord} target={terminals.current} here={location.origin + address} onclose={() => terminals.close()} />{/if}
    {#if selectedThread && data}{#key selectedThread.id}<div class="under" inert={!!terminals.current}><ThreadPane delivered={(message, source) => messageDelivery(data!, selectedThread!, message, source)} recovery={recovery ? statusNotice : undefined} reading={reading?.thread === selected ? reading : undefined} refresh={(speculative) => { refreshAfterCommit = true; return refresh(speculative ? 'speculative' : 'confirm'); }} {data} available={conversationAvailable} observedSpeculatively={observedSpeculatively} {root} {token} {connected} {pending} busy={outbox.busy} here={location.origin + address} thread={selectedThread} send={outbox.send} disabled={blocked} {outbox} {upload} {download} {loadImage} {loadEvidence} {close} {open} {visit}>
      {#snippet delivery()}<Delivery data={data!} thread={selectedThread!} />{/snippet}{#snippet status()}<InputStatus data={data!} thread={selectedThread!} {connected} {pending} busy={outbox.busy} />{/snippet}</ThreadPane></div>{/key}{/if}
    {#if showCompany}<CompanySettings bind:settings={appSettings} edits={editsOf(shown.actor)} data={shown} {root} {endpoint} {token} {wide} online={connected && !unsettled} version={release.version} now={clockNow} whole={wholeNow} {disconnect} onclose={() => showCompany = false}>{#snippet notice()}{#if showNotice}{@render statusNotice()}{/if}{/snippet}</CompanySettings>{/if}
    </div>
    {/key}
  {/if}
  {#if !keying && !panelCovered && (dock.pane || !covered) && dock.host === 'shell' && dock.current}<div class="keyboard">{@render dock.current.keys()}</div>{/if}
  {#if (!shown || keying) && showNotice}<div class="detached-notice">{@render statusNotice()}</div>{/if}
  {#if targetRefreshing && shown && !keying && !targetLoading}<Notice id="workspace-target-updating" tag="div" class="notice target-updating">Updating the conversation…</Notice>{:else if tapWaits}<Notice id="workspace-tap-loading" tag="div" class="notice target-updating">Loading…</Notice>{/if}
</div>
