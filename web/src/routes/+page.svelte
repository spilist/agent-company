<script lang="ts">
  import { PageRelease } from '../release.svelte.ts';
  import './page.css';
  import { trackBrowserTimings } from '../browserTimings.svelte.ts';
  import { KeyboardDock } from '../keyboard.svelte.ts';
  import { setContext, onMount, tick, untrack } from 'svelte';
  import SettingsModal from '../../../vendor/overlord/web/src/SettingsModal.svelte'; import ViewportReading from '../ViewportReading.svelte';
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
  import Notice from '../Notice.svelte';
  import Sidebar, { type RailPanel } from '../Sidebar.svelte';
  import RailPanelView from '../RailPanel.svelte';
  import { again, firstRead, keepsTag, readsAgain, received, recover, receiptTimeoutMs, takes, takesDrafts } from '../compose.generated';
  import QuestionCard from '../QuestionCard.svelte'; import { chosen } from '../answer-target.svelte.ts'; import { composing, forgetHeld, spend } from '../drafts.svelte.ts';
  import Composer from '../Composer.svelte';
  import Decisions from '../Decisions.svelte';
  import Goals from '../Goals.svelte'; import GoalPulses from '../GoalPulses.svelte';
  import Waiting from '../Waiting.svelte';
  import Links from '../Links.svelte'; import WorkSummary from '../WorkSummary.svelte'; import ResponsePerformance from '../ResponsePerformance.svelte';
  import Releases from '../Releases.svelte';
  import RepositoryFiles from '../RepositoryFiles.svelte';
  import { chooseTheme, nextTheme, rememberOverlord, storedTheme, type Theme } from '../theme';
  import { updateFavicon } from '../favicon';
  import { pushTargetMatches, pushTargetMessage } from '../pushTargets';
  import { loadOverlordFonts } from '../fonts';
  import Reader, { readerRoute } from '../Reader.svelte';
  import { downloadWiki, publication } from '../wikiLinks.ts'; import { identityReader } from '../identity.ts';
  import ThreadPane from '../ThreadPane.svelte'; import TerminalPanel from '../TerminalPanel.svelte'; import { terminals } from '../terminal.svelte.ts';
  import { asksOf, boardKeyOf, carry, heldBy, nextThread, lacking, scopeHeaders, type Held, scopeOfPath, stillBuilding, threadOfPath, type Intent } from '../boardScope.ts';
  import { workspaceAccessKey, actorName, addressOf, isFirst, isScreen, keyOfTarget, mergeScreen, screenHeaders, outgoingComments, placeOf, pressed, repositoryAddress, repositoryOf, segmentOf, type Departing, type Draft, type First, type Outbox, type Question, type Submission, type SavedSubmission, type Sent, type Target, type Workspace, cachedRead, draftStore, narrow } from '../workspace.ts';
  const dock = setContext(KeyboardDock, new KeyboardDock(() => wide)); setContext('connected', () => connected);
  let data = $state.raw<Workspace | null>(null);
  // A phone at the company's own address first reads only its decisions and boards; what needs the full board asks for it once, and the first read is never drawn after it.
  const asks = asksOf(); let first = $state.raw<First | null>(null), asked = $state(false), firstTag = '', takeFirst = (next: First | null, known = '"changed"') => { first = next; firstTag = next ? known : ''; }, rooted = false, queued: { actor: string; run: () => void; from?: string; need?: string } | undefined, carried: { actor: string; thread: string; id: string }[] = []; // carried: decisions open in place on the first view, the last continued in its conversation when the board replaces the view; a control used outside them (not a notice), Back, Write, Send or another identity drops them
  let fullDecisions = $state<ReturnType<typeof Decisions>>();
  let unsure = $state(0); const shown = $derived<First | Workspace | null>(data ?? first);
  let receipt = $state<{ said: string; thread: string } | null>(null), restoring = $state(false);
  const needsRecovery = (seen: First) => recover(!!loadPending(seen.actor) && pending?.input.command.operation !== 'answer', composing(seen.actor), first?.actor === seen.actor);
  const firstWanted = (seen: First | null) => firstRead(narrow(), rooted && view === 'boards', !!seen?.written, !!seen && needsRecovery(seen), asked);
  let token = $state(''), accessKey = $state('');
  let connected = $state(false), missed = false; // Safari cancels a request as soon as another page opens while it still shows this one: one network miss of the observation waits for the next.
  const staleAlertMs = 9000;
  let lastObservationAt = $state(0), disconnectedSince = $state(0), clockNow = $state(Date.now()), connectionKind = $state<'' | 'network' | 'read'>(''); let busy = $state(false), activeSubmission = $state('');
  const connectionAlert = $derived(connectionKind === 'read' || (disconnectedSince > 0 && clockNow - disconnectedSince >= staleAlertMs)); let loaded = $state(false);
  let error = $state(''), connectionError = $state(''), tag = '';
  let reading = $state<{ thread: string; id: string }>(), selected = $state(''); let zoomed = $state(''), repo = $state('');
  let view = $state<'boards' | 'recent' | 'links'>('boards');
  snapshot({ id: 'links', capture: () => view === 'links', restore: links => { if (links) view = 'links'; } });
  let sideMode = $state<'boards' | 'terminals'>('boards'), sideKey = $state(0); let theme = $state<Theme>(storedTheme()); let fontsFrom = '';
  $effect(() => { const from = shown?.overlord; if (from && from !== fontsFrom) { fontsFrom = from; rememberOverlord(from); loadOverlordFonts(from); } });
  const waiting = $derived((shown?.decisions ?? []).length); $effect(() => { updateFavicon(waiting > 0); });
  const cycleTheme = () => { theme = nextTheme(theme); chooseTheme(theme); };
  let wide = $state(true); $effect(() => { const query = matchMedia('(min-width: 900px)'); const set = () => { if (wide !== query.matches) { dock.current?.flush(); } wide = query.matches; }; set(); query.addEventListener('change', set); return () => query.removeEventListener('change', set); });
  let collapsed = $state(false), menu = $state(false);
  let unanswered = $state(0), entering = $state(false), pending = $state<SavedSubmission | null>(null), written = $state<Draft[]>([]), draftEpoch = 0, reason = ''; const holds = new Set<() => Promise<boolean>>(), settling = new Set<Promise<boolean>>();
  function settle(change: () => Promise<boolean>) { reason = ''; const work = change(); settling.add(work); void work.finally(() => settling.delete(work)); return work; }
  let sending = $state(false); const root = resolve('/');
  const release = new PageRelease(root, () => busy || sending || !!settling.size || !!holds.size, () => !!terminals.current, () => view, () => shown?.actor);
  onMount(() => release.watch());
  let connection = 0, departing = $state<Departing[]>([]), saved = $state<Submission[]>([]), failures = $state<Record<string, string>>({}), refused = false;
  const outgoing = $derived(data ? outgoingComments(data, saved, departing, pending, activeSubmission) : []);
  const unsent = $derived(written.filter(w => !outgoing.some(row => row.id === w.id)));
  const readerNav = readerRoute(), readingPage = $derived(readerNav.active);
  let visited = (performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming | undefined)?.type !== 'navigate'; let landing = $state<string[] | null>(null), lost = $state(false), showCompany = $state(false), filesRepo = $state('');
  let settings = $state<AppSettings>(loadLocalSettings());
  function updateSettings(next: AppSettings) { settings = next; saveLocalSettings(next); if (data?.overlord) void pushSettingsToHosts([data.overlord], next); }
  let wipLimit = $state<number>(), wipReason = $state('');
  $effect(() => { if (data && wipLimit === undefined) wipLimit = data.wip.max_open_goals; });
  let retroHour = $state<number>(), retroMinute = $state<number>(), retroPeriod = $state<number>(), retroReason = $state('');
  $effect(() => { if (data && retroHour === undefined) { const [h, m] = data.retro.time_kst.split(':').map(Number); retroHour = h; retroMinute = m; retroPeriod = data.retro.period_hours; } });
  let seatSkip = $state(''), seatReason = $state(''), seatOn = $state(false), seatVersion = $state(0), seatDirty = $state(false);
  $effect(() => { if (data?.seat && !seatDirty) { seatOn = data.seat.enabled; seatSkip = data.seat.skip.join(','); seatVersion = data.seat.version; } });
  let accepted = $state(''), needsLogin = $state(false), rejected = false, keyRefused = $state(false), observation: AbortController | undefined; let scope = $state(''), intent = $state.raw<Intent>(null), again503: ReturnType<typeof setTimeout> | undefined;
  let refreshing = false, refreshAfterCommit = false, nextFull = false, screenApplied = false, refreshEpoch = 0, commitEpoch = 0, staleReads = 0, held: Held = {};
  type RefreshKind = 'normal' | 'click' | 'confirm' | 'speculative'; let activeRefreshKind: RefreshKind | null = null, queuedPrepare = '', queuedConfirm = false, observedSpeculatively = $state(false);
  let targetLoading = $state(false), targetRefreshing = $state(false); const imageUrls = new Set<string>(), endpoint = `${root.replace(/\/$/, '')}/api`;
  const selectedThread = $derived(data?.threads.find(t => t.id === selected));
  const conversationAvailable = $derived(!!selectedThread && !readingPage && !filesRepo && !showCompany && !terminals.current && !(menu && !wide) && !targetLoading && !needsLogin);
  const attentionCount = $derived(waiting + (shown?.threads.filter(t => t.status.also_needs_me).length ?? 0));
  const place = $derived(selectedThread && data ? [placeOf(data, selectedThread), selectedThread.id] : zoomed ? [zoomed] : []);
  const address = $derived(!data ? root : place.length ? addressOf(data, root, place[0], place[1]) : repo ? repositoryAddress(root, repo) : root);
  let typed = 0; const boardPage = () => selected ? undefined : `${typed}:${view}:${address}:${location.href}`;
  const showNotice = $derived(error || (connectionAlert && connectionError) || (pending && !pending.committed && `${pending.actor}:${pending.input.key}` !== activeSubmission));
  const covered = $derived(!wide && (!!selectedThread || !!filesRepo || menu));
  $effect(() => { if (dock.current && (needsLogin || (covered && !dock.pane))) { const { flush } = dock.current; flush(); dock.release(flush); } });
  $effect(() => dock.measureBoard());
  const recovery = $derived(showNotice && !needsLogin && selectedThread && pending && !pending.committed);
  const zoomedBoard = $derived(data?.boards.list.find(b => b.key === zoomed)), repository = $derived(data?.repositories.find(r => r.slug === repo));
  const blocked = $derived(busy || !!(pending && !pending.committed) || !token || token !== accepted);
  const outbox: Outbox = {
    get actor() { return shown!.actor; }, get connection() { return connection; },
    writes: new Map(), posted: id => !!data?.comments.some(c => c.id === id),
    get outgoing() { return outgoing; }, get failures() { return failures; },
    get items() { return unsent; }, get locked() { return pending && !pending.committed ? pending.input.key : null; }, held: key => unconfirmed()?.draft?.key === key, get sending() { return sending; }, get online() { return !blocked; }, get reason() { return reason; },
    write: (command, id = crypto.randomUUID(), posting) => settle(async () => { carried = []; const known = written.find(w => w.id === id)?.command.body ?? data?.comments.find(c => c.id === id)?.body; if (known === command.body) return true; if (known !== undefined) id = crypto.randomUUID();
      if (posting) departing = [{ key: id, command, saving: true }];
      const kept = await draft(id, 0, command);
      if (kept) { written = [...written.filter(w => w.id !== id), kept]; forgetHeld(id); }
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
    message => error = message, (message, reread) => { reason = message; if (reread) void refresh('confirm'); });
  async function sendAll(prepare?: () => Promise<boolean>) {
    if (sending || blocked) return; carried = [];
    const epoch = connection, from = boardPage(); sending = true;
    // The draft exists briefly between PUT and POST. A poll spanning that interval cannot tell it from an older draft.
    if (first) { receipt = null; observation?.abort(); }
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
        if (!await send(command, key, undefined, openFrom) && !refused) break;
        departing = departing.filter(item => item.key !== key);
      }
    } finally { departing = []; sending = false; if (first) void refresh('confirm'); release.settled(!written.length && (!pending || !!pending.committed)); }
  }
  async function refresh(kind: RefreshKind = 'normal') {
    if (!token || (first && sending)) return;
    if (refreshing) { if (kind === 'confirm') { queuedConfirm = true; refreshAfterCommit = true; } return; }
    if (queuedConfirm && kind !== 'click') { kind = 'confirm'; queuedConfirm = false; }
    const speculative = kind === 'speculative';
    const epoch = ++refreshEpoch;
    const gone = elsewhere(); if (first && !data && (gone || needsRecovery(first))) restoring = true;
    refreshing = true; refreshAfterCommit = false; activeRefreshKind = kind;
    const wanted = intent, scoping = restoring || gone ? '' : wanted?.kind === 'scope' ? wanted.key : !wanted && data && scope ? scope : '', whole = !!gone || wanted?.kind === 'whole';
    const sent = token, firstOnly = !scoping && !whole && !data && firstWanted(first), known = firstOnly ? first && firstTag : scoping ? !!data && scope === scoping && tag : data && !scope && !gone && tag;
    const observationEpoch = commitEpoch, drafted = draftEpoch, controller = new AbortController(); observation = controller; let answered = false;
    try {
      const active = wanted?.kind === 'scope' && wanted.thread ? wanted.thread : data ? nextThread(data, held, selected, spans > 0, new URLSearchParams(readingPage ? location.search : '')) : selected;
      const headers = { 'AC-View': firstOnly ? 'first' : 'board', Authorization: `Bearer ${sent}`, ...(known ? { 'If-None-Match': known } : {}), ...(firstOnly ? { 'AC-Wait': 'bounded' } : {}), ...(scoping ? scopeHeaders(scoping, data, scope, active, wanted) : !firstOnly && data && !scope && !nextFull && !whole ? screenHeaders(data, active) : {}) }; nextFull = false;
      const response = await fetch(`${endpoint}/state`, { headers, signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10000)]) });
      // An answer to a key no longer in use belongs to nobody on this page.
      if (controller.signal.aborted || token !== sent || epoch !== refreshEpoch) return;
      if (response.status === 401) { rejected = keyRefused = true; clearAccess(); }
      const wait = (firstOnly || scoping) && response.status === 503 ? await stillBuilding(response) : null; if (wait !== null && (controller.signal.aborted || token !== sent || epoch !== refreshEpoch)) return;
      if (wait !== null) { missed = false; answered = true; clearTimeout(again503); again503 = setTimeout(() => void refresh(), wait); return; }
      const unchanged = response.status === 304 && (firstOnly ? first : scoping ? scope === scoping && data : data);
      if (!response.ok && !unchanged) throw new Error(response.status === 401 ? 'The access key was not accepted.' : `Workspace unavailable (${response.status}).`);
      const answer: First | Workspace = unchanged || await response.json();
      if (controller.signal.aborted || token !== sent || epoch !== refreshEpoch) return; missed = false; answered = true; lastObservationAt = Date.now(); disconnectedSince = 0; connectionKind = ''; keyRefused = false; if (response.headers.get('AC-Stale') !== '1') staleReads = 0; else if (!staleReads++) refreshAfterCommit = true; else { clearTimeout(again503); again503 = setTimeout(() => void refresh(), 1000); } // Any answer, drawn or not, ends a miss; a fault in reading it is no network miss.
      if (firstOnly) { // Drafts, a saved submission or kept text of this identity need the full board from now on, as does an answer that is not a first view.
        if (isFirst(answer) && (answer.written || needsRecovery(answer))) restoring = true;
        if (!isFirst(answer) || !firstWanted(answer)) asked = true;
        if (!isFirst(answer) || !takes(true, firstWanted(answer), !!data)) return;
        if (answer.actor !== first?.actor) { ++connection; queued = undefined; carried = []; receipt = null; pending = null; written = []; failures = {}; }
        const drawn = asks.drawn(answer, response.headers.get('AC-Stale') !== '1' && observationEpoch === commitEpoch); takeFirst(drawn, drawn === answer ? response.headers.get('ETag') ?? '' : undefined); unsure = staleReads ? unsure || Date.now() : 0; restoring = false; connected = true; accepted = sent; needsLogin = entering = false; connectionError = ''; return;
      }
      if (isFirst(answer)) throw new Error('Expected the full board.');
      if (wanted?.kind === 'scope' && intent !== wanted) return;
      const screen = isScreen(answer), scoped = !!scoping && (!!unchanged || answer.scope === scoping);
      if (!scoped && screen && (!data || !!scope || answer.actor !== data.actor)) { if (scoping) intent = { kind: 'whole' }; nextFull = true; refreshAfterCommit = true; return; } if (screen) screenApplied = true;
      const fresh = scoped && (!data || scope !== scoping || answer.actor !== data.actor);
      const read = unchanged ? data! : screen && !fresh ? mergeScreen(data!, answer) : answer, current = drafted === draftEpoch, latest = response.headers.get('AC-Stale') !== '1' && observationEpoch === commitEpoch, snapshot = scoped && latest ? read : asks.drawn(read, latest);
      const changedActor = snapshot.actor !== shown?.actor, draftsCurrent = current && response.headers.get('AC-Stale') !== '1';
      if (changedActor) { written = []; takeFirst(null); carried = []; queued = undefined; receipt = null; reason = ''; }
      if (needsLogin || changedActor) { ++connection; departing = []; saved = []; failures = {}; pending = loadPending(snapshot.actor); }
      else if (first && !pending) pending = loadPending(snapshot.actor);
      saved = saved.filter(item => !snapshot.comments.some(c => c.id === item.key));
      if (readsAgain(current)) refreshAfterCommit = true; if (takesDrafts(draftsCurrent, !!unchanged)) written = snapshot.drafts ?? [];
      if (pending?.committed && pending.actor === snapshot.actor && observationEpoch === commitEpoch &&
          (pending.input.command.operation !== 'comment' || snapshot.comments.some(c => c.id === pending!.input.key))) {
        forget(pending); pending = null;
      }
      if (!data) release.restore(snapshot.actor, v => view = v);
      restoring = false; observedSpeculatively = speculative; if (!unchanged) { held = heldBy(fresh ? {} : held, answer, screen, active); snapshot.lacking = lacking(held, snapshot); } data = snapshot; tag = keepsTag(draftsCurrent) ? response.headers.get('ETag') ?? '' : ''; connected = true; accepted = sent; needsLogin = entering = false; connectionError = ''; if (scoped) { scope = scoping; if (latest) { const known = asks.drawn(carry(first, snapshot, active), true); if (first) takeFirst(known); } } else { scope = ''; takeFirst(null); } if (intent === wanted) intent = null;
      if (gone && pending === gone && response.headers.get('AC-Stale') !== '1') { pending = outbox.posted(gone.input.key) ? { ...gone, committed: true } : null; if (pending && gone.draft) spend(gone.draft, gone.actor); } if (landing && lands(landing)) { const at = landing; landing = null; arrive(at); } targetLoading = false; if (screen && (snapshot.screen_pending || (spans && snapshot.lacking?.size && nextThread(snapshot, held, selected, true, new URLSearchParams(readingPage ? location.search : '')) !== active))) refreshAfterCommit = true;
      const due = queued && (!scoped || queued.need === scoping); const kept = scoped ? undefined : carried.at(-1); if (!scoped) carried = []; if (queued && due) { const { actor, run } = queued; queued = undefined; if (actor === snapshot.actor) { if (scoped) run(); else void tick().then(run); } } else if (!queued && kept?.actor === snapshot.actor && view === 'boards' && !(menu && !wide) && !inlinePanel && !terminals.current && !showCompany) void tick().then(() => open(kept.thread, kept.id));
      if (scoped) void tick().then(() => { if (scope && !place.length && !lost && !landing && !intent) leaveScope(); });
    } catch (cause) {
      if (controller.signal.aborted || epoch !== refreshEpoch) return;
      if (!speculative || rejected) { const network = cause instanceof TypeError && !answered;
        if (network && connected && !missed) { missed = true; if (targetLoading || targetRefreshing) refreshAfterCommit = true; return; }
        if (connected || !disconnectedSince) disconnectedSince = Date.now(); connected = false;
        connectionKind = network ? 'network' : 'read'; connectionError = cause instanceof Error ? cause.message : String(cause); targetLoading = false; }
    } finally { // The first call waits for the full board it led to, so nothing asks for a key meanwhile.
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
    if (unanswered && !needsLogin && !entering && connectionKind === 'read') connectionError = `${keyRefused ? 'The access key was not accepted. ' : ''}The workspace has not answered yet.`;
    if (typeof answer === 'object') { token = answer.credential; await connect(); } else if (answer === 'refused') { needsLogin = true; targetLoading = false; }
  });
  function reconnect(kind: RefreshKind = 'confirm') { if (token) void refresh(kind); else if (!needsLogin) void identify(); }
  async function connect() { error = ''; sessionStorage.setItem(workspaceAccessKey, token); await refresh(); }
  function clearAccess() {
    token = ''; tag = ''; sessionStorage.removeItem(workspaceAccessKey);
    if (data) data = readingPage ? null : { ...data, comment_cursors: {}, amendment_cursors: {} };
  }
  async function disconnect() {
    ++connection; observation?.abort(); connected = false; needsLogin = true; showCompany = false; takeFirst(null); queued = undefined; asked = false;
    clearAccess();
  }
  function sendFailure(key: string, detail: string) { if (written.some(w => w.id === key && w.command.thread === selected)) failures[key] = detail; else error = detail; }
  function unconfirmed() { const other = !pending || pending.committed ? loadPending(shown!.actor) : null; if (other && !other.committed) pending = other; return pending && !pending.committed ? pending : null; }
  async function send(command: Record<string, unknown>, key: string = crypto.randomUUID(), draft?: Sent, openFrom?: string) {
    if (blocked || !shown || unconfirmed()) return false;
    const submission = { input: { key, command }, draft, actor: shown.actor, previousComment: data && command.operation === 'comment' ? data.comments.filter(c => c.thread === command.thread && c.actor === 'commander').at(-1)?.id ?? null : null };
    try { localStorage.setItem(`ac.pending.actor.${submission.actor}`, JSON.stringify(submission)); }
    catch { sendFailure(key, 'Not sent. This browser could not save the request for retry.'); return false; }
    pending = submission;
    return await retry(command.operation === 'discuss' ? openFrom : undefined);
  }
  const elsewhere = () => pending && !pending.committed && !busy && !outbox.posted(pending.input.key) && loadPending(pending.actor)?.input.key !== pending.input.key ? pending : null;
  async function retry(openFrom?: string) {
    if (elsewhere()) { void refresh('confirm'); return false; }
    if (!pending || pending.committed || busy || pending.actor !== shown?.actor) return false;
    busy = true; error = '';
    const epoch = connection, submission = pending; activeSubmission = `${submission.actor}:${submission.input.key}`;
    const current = () => epoch === connection && shown?.actor === submission.actor && pending?.actor === submission.actor && pending.input.key === submission.input.key;
    try {
      const response = await fetch(`${endpoint}/commands`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }, body: JSON.stringify(submission.input), signal: AbortSignal.timeout(receiptTimeoutMs) });
      if (response.status >= 500 || response.status === 401) throw new Error(`Workspace unavailable (${response.status}).`);
      const result = await response.json().catch(cause => { if (response.ok) throw cause; return {}; });
      if (!response.ok) {
        const detail = result.error ?? 'The operation was rejected. Read the current conversation before trying again.', key = submission.input.key;
        forget(submission);
        if (current()) {
          refused = true;
          pending = null;
          departing = departing.filter(item => item.key !== key);
          sendFailure(key, detail);
          await refresh('confirm');
        }
        return false;
      }
      if (first && (result.key !== submission.input.key || result.actor !== submission.actor || !result.result?.thread)) throw new Error('Could not confirm the request receipt.');
      if (current()) { written = written.filter(w => w.id !== submission.input.key); ++draftEpoch; }
      if (data && current() && openFrom && openFrom === boardPage()) selected = result.result.thread;
      submission.committed = true; forgetHeld(submission.input.key); if (submission.draft) spend(submission.draft, submission.actor); if (submission.input.command.operation === 'answer') { asks.settled(String(submission.input.command.question)); if (first) takeFirst(asks.drawn(first, false)); }
      const { operation, body, question } = submission.input.command, chosen = operation === 'answer' && !selected;
      if (received(!!first, current(), operation === 'discuss' || chosen)) {
        forget(submission); pending = null; ++commitEpoch; receipt = { said: chosen ? `Answer recorded: “${body}”` : 'Request received.', thread: result.result.thread }; if (chosen) { carried = carried.filter(c => c.id !== question); scrollToStart(); } return true; }
      if (loadPending(submission.actor)?.input.key === submission.input.key) localStorage.setItem(`ac.pending.actor.${submission.actor}`, JSON.stringify(submission));
      if (current()) {
        if (submission.input.command.operation === 'comment' && !data?.comments.some(c => c.id === submission.input.key)) saved.push(submission.input);
        pending = { ...submission }; ++commitEpoch; refreshAfterCommit = true;
        await refresh('confirm');
      }
      return true;
    } catch (cause) {
      if (current()) { if (first) restoring = needsRecovery(first); error = cause instanceof Error ? cause.message : String(cause); }
      return false;
    }
    finally { busy = false; activeSubmission = ''; if (!sending) release.settled(submission.committed); }
  }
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
    drop(); dismissPanel(); terminals.leave(); reading = decision ? { thread: id, id: decision } : undefined; selected = id; menu = false; if (screenApplied && data && !readingPage && !(scope && data.comment_cursors?.[id])) { refreshAfterCommit = true; void refresh(); }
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
  function leaveScope() { const waited = intent?.kind === 'scope'; drop(); if (!scope) { if (waited) supersede(); return; } if (first) { unsure = Date.now(); staleReads = 0; } data = null; scope = ''; tag = ''; intent = null; screenApplied = false; rooted = true; if (location.pathname !== root || location.search) history.pushState(history.state, '', root); supersede(); }
  const loadedBoard = $derived(!!data); function wholeNow() { if ((!data || scope) && (data ? intent?.kind !== 'whole' : !asked || !refreshing || !!intent)) need(); } let spans = 0; const spanning = () => { wholeNow(); spans++; return () => { spans--; }; }; $effect(() => { if ((readingPage ? token : view !== 'boards') && loadedBoard) return untrack(spanning); }); $effect(() => { if (readingPage && readerNav.at) untrack(() => void refresh()); });
  const gate = <A extends unknown[]>(action: (...args: A) => void) => (...args: A) => need(() => action(...args)); async function answerHere(command: Record<string, unknown>) { if (sending || blocked) return false; sending = true; receipt = null; observation?.abort(); try { return await send(command); } finally { sending = false; void refresh('confirm'); } }
  $effect(() => { if ((wide || view !== 'boards') && first && !data) need(undefined, wide && view === 'boards'); });
  const readings = new Map<string, { id: string }>(), readingOf = (id: string) => readings.get(id) ?? readings.set(id, { id }).get(id)!; // A card read first opens once at its grounds, like a conversation opened at a decision.
  let inlinePanel = $state<RailPanel>(); $effect(() => { if ((inlinePanel === 'Tokens' && !shown?.overlord && shown?.actor !== 'commander') || (inlinePanel === 'Machines' && !shown?.seat?.machines)) inlinePanel = undefined; });
  function dismissPanel() { inlinePanel = undefined; }
  function togglePanel(panel: RailPanel) { if (inlinePanel !== panel) drop(); inlinePanel = inlinePanel === panel ? undefined : panel; }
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
  function goHome() { company(); view = 'boards'; sideMode = 'boards'; lost = false; ++sideKey; } Object.assign(terminals, { prepare: () => { drop(); dismissPanel(); menu = false; }, list: () => { dismissPanel(); sideMode = 'terminals'; if (wide) collapsed = false; else menu = true; } });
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
    const timer = setInterval(wake, 3000), clock = setInterval(() => { clockNow = Date.now(); }, 1000);
    const back = () => { if (readerNav.popped() || terminals.popped()) return; queued = undefined; carried = []; if (!readingPage) { visited = true; landing = here(); if ((scope || intent?.kind === 'scope') && !landing.length && !location.search) { landing = null; selected = ''; zoomed = ''; leaveScope(); } else if (landing.length || location.search) need(undefined, false, scopeFor(scopeOfPath(landing)), threadOfPath(landing) || undefined); } };
    const pushed = (event: MessageEvent) => {
      const message = pushTargetMessage(event); if (!message) return;
      const matches = !!token && !needsLogin && !readingPage && pushTargetMatches(message.target, root, location.origin, location.pathname, address);
      if (matches) { if (message.type === 'ac-push-open') openPushTarget(); else if (message.type === 'ac-push-prepare') preparePushTarget(message.target.href); }
      event.ports[0]?.postMessage(matches);
    };
    if (navigator.serviceWorker?.addEventListener) navigator.serviceWorker.addEventListener('message', pushed);
    window.addEventListener('online', wake); document.addEventListener('visibilitychange', wake); window.addEventListener('popstate', back); window.addEventListener('notice-input', writing);
    return () => { stopTiming(); observation?.abort(); clearTimeout(again503); clearInterval(timer); clearInterval(clock); if (navigator.serviceWorker?.removeEventListener) navigator.serviceWorker.removeEventListener('message', pushed); window.removeEventListener('online', wake); window.removeEventListener('popstate', back); window.removeEventListener('notice-input', writing); document.removeEventListener('visibilitychange', wake); for (const url of imageUrls) URL.revokeObjectURL(url); };
  });
  $effect(() => { if (loaded) { try { localStorage.setItem('ac.side', collapsed ? 'collapsed' : 'open'); } catch { /* @recovery Disposable view state. */ } } });
  $effect(() => { if (data && landing && lands(landing)) { const at = landing; landing = null; arrive(at); } else if (scope && zoomed && zoomed !== scope && !intent) need(undefined, false, zoomed, selected || undefined); });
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
{#snippet statusNotice()}
  {#if pending}
    <Notice id="workspace-pending" tag="div" class={`notice${recovery ? ' recovery' : ''}`}>
      <p>{pending.committed ? 'Message saved; waiting for the workspace to update.' : ['comment', 'discuss'].includes(String(pending.input.command.operation)) ? 'A message has no confirmed receipt. Your original input is saved.' : 'This change is not confirmed saved. Your input is kept; retry to make sure it went in.'}</p>
      {#if !pending.committed}<button type="button" disabled={busy || token !== accepted} onclick={() => void retry()}>Retry saved submission</button>{/if}
      {#if !connected && (token || !needsLogin) && (shown || (token && !keying))}<button type="button" onclick={() => reconnect()}>Reconnect</button>{/if}{@render keyOffer()}
    </Notice>
  {:else if !connected && connectionAlert && (shown || (token && !needsLogin))}
    <Notice id="workspace-disconnected" tag="div" class={`notice${recovery ? ' recovery' : ''}`}>
      <p>{shown ? 'Disconnected · showing last observation. ' : ''}{error || connectionError}</p>
      {#if token || !needsLogin}<button type="button" onclick={() => reconnect()}>Reconnect</button>{/if}{@render keyOffer()}
      {#if error}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}
    </Notice>
  {:else if error || (connectionAlert && connectionError)}
    <Notice id="workspace-error" tag="div" class={`notice${recovery ? ' recovery' : ''}`}>
      <p>{error || connectionError}</p>
      {#if error}<button aria-label="Dismiss notice" onclick={() => error = ''}>×</button>{/if}
    </Notice>
  {/if}
{/snippet}
{#snippet keyOffer()}{#if unanswered >= (keyRefused ? 1 : 5) && !token && !keying}<button type="button" onclick={() => entering = true}>Enter an access key</button>{/if}{/snippet}
{#snippet targetSkeleton()}
  <main class="stage target-stage"><Notice id="workspace-target-loading" tag="div" class="target-skeleton">
      <span class="target-skeleton-label">{unanswered || disconnectedSince > 0 ? 'Connecting to the workspace… retrying.' : targetLoading ? 'Updating the conversation…' : 'Opening workspace…'}</span>{@render keyOffer()}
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
  if (pressed(e) === 'send') { e.preventDefault(); void sendAll(); }
}} />
<div class="shell" class:withPanel={!!inlinePanel}>
  <div class="top">{#if restoring}<Notice id="workspace-restoring" tag="div" class="notice update">Loading the full board to recover saved drafts or check delivery.</Notice>{/if}{#if release.ready && !terminals.current}<Notice id="workspace-new-version" tag="div" class="notice update">New version ready</Notice>{/if}{#if shown && !keying && !showCompany && showNotice && !recovery}{@render statusNotice()}{/if}{#if shown && !keying && !showCompany && !connected && !showNotice}<Notice id="workspace-stale" tag="p" class="stale-bar">Last updated {Math.max(0, Math.round((clockNow - (lastObservationAt || clockNow)) / 1000))}s ago · reconnecting…</Notice>{/if}{#if shown && !keying}<RailPanelView data={shown} {root} {token} open={gate(open)} active={inlinePanel} whole={() => need()} />{/if}</div>
  {#if keying}
    <main class="welcome"><h1>Connect to the workspace</h1><p class="welcome-copy">{needsLogin ? 'Enter your access key to open the shared workspace.' : 'The workspace has not answered yet. It still opens by itself once it recognizes you.'}</p><form class="connect" onsubmit={e => { e.preventDefault(); token = accessKey; accessKey = ''; if (readingPage) needsLogin = false; void connect(); }}><label>Access key<input type="password" autocomplete="off" bind:value={accessKey} disabled={!loaded} required /></label><button class="primary" disabled={!loaded}>Connect</button></form></main>
  {/if}
  {#snippet readOnly(question: Question)}<QuestionCard {root} data={shown!} {question} reading={readingOf(question.id)} disabled={blocked} choose={body => answerHere({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body })} visit={visitThere} {loadImage} {loadEvidence} answer={() => { openThere(question.thread, question.id); if (queued) queued.from = question.id; }} />{/snippet}
  {#if opening || (targetLoading && !readingPage && !keying)}{@render targetSkeleton()}{/if}
  {#if readingPage}
    {#if token && !keying}
      {#key token}<main class="stage reader-stage"><Reader route={readerNav} origin={readerNav.embedded ? (readerNav.source ?? (filesRepo ? 'Files' : view === 'links' ? 'Links' : 'Back')) : undefined} {root} {data} {token} boardFailed={!!connectionError} {download} {loadImage} disabled={blocked} /></main>{/key}
    {/if}
  {/if}{#if shown && (!readingPage || readerNav.embedded)}
    {#key shown.actor}
    <div hidden={keying || readingPage || targetLoading} inert={targetLoading} class="frame" style:--board-dock={dock.boardHeight + 'px'} class:collapsed class:railVisible={!!shown.overlord || shown.actor === 'commander' || !!shown.seat?.machines}>
    {#key sideKey}<Sidebar whole={spanning} disclosure={{ active: inlinePanel, toggle: togglePanel }} data={shown} {root} {token} {wide} {zoomed} {view} {collapsed} {menu} {theme} {cycleTheme} companyInfo={gate(() => { dismissPanel(); showCompany = !showCompany; })} setView={v => { const go = () => { if (v === 'boards') drop(); dismissPanel(); view = v; if (v === 'links') { selected = ''; scrollToStart(); } }; if (v === 'boards') go(); else need(go); }} toggle={toggleSide} zoomTo={zoomThere} open={openThere} {send} disabled={blocked} visit={visitThere} mode={sideMode} setMode={m => { if (m === 'terminals') drop(); dismissPanel(); sideMode = m; }} home={goHome} />{/key}
    <main class="workspace stage board-stack" class:reading={!!selectedThread} inert={covered || !!terminals.current}>
      {#if view !== 'links' && !zoomedBoard}
        <Composer grouped context="board.main" thread={null} target={{ kind: 'main' }} {outbox} {upload} {loadImage} label="New request" placeholder="Request…" />
      {/if}<div class="board-content">
      {#if lost}<Notice id="workspace-not-found" tag="p" class="scope">Not found: this address names no conversation or board here. <button onclick={() => { lost = false; if (scope) company(); }}>Go to the boards</button></Notice>{/if}
      {#if !data || !home}{#if first}<Notice id="workspace-first-read" tag="p" class="scope first-read">{asked ? (connectionError ? `The full board could not be read: ${connectionError}` : 'Loading the full board…') : ''}{#if receipt && !asked}<span class="receipt"><span>{receipt.said}</span> <button type="button" onclick={() => openThere(receipt!.thread)}>Open it ↗</button></span>{/if}<button type="button" disabled={asked} onclick={() => need()}>Open goals and conversations</button>{#if unsure && clockNow - unsure >= 1000 && !asked}<span class="updating" aria-live="off">Updating…</span>{/if}</Notice>
        <Decisions loadHistory={gate(() => fullDecisions?.showHistory())} data={first} {root} open={openThere} visit={visitThere} enter={gate(enter)} push={connected && !showCompany && first.actor === 'commander' ? { endpoint, token } : undefined} grounds={readOnly} follow={(question, on) => { carried = carried.filter(c => c.id !== question.id); if (!on && queued?.from === question.id) drop(); if (on && first) { queued = undefined; carried.push({ actor: first.actor, thread: question.thread, id: question.id }); } }} /><GoalPulses data={first} {root} open={openThere} zoom={zoomThere} />{/if}
      {:else if view === 'links'}
        <Links read={readerNav.open} {data} {root} {endpoint} {token} zoom={zoomTo} />
      {:else if scope && zoomed !== scope}<h1>{zoomedBoard?.title}</h1><p class="muted">Loading this board…</p>{:else}
        {#if repo && repository?.checkout && data.actor === 'commander'}<div class="files-bar"><button type="button" onclick={() => { drop(); filesRepo = repo; }}>Files</button></div>{/if}{#if unsent.length}<button class="send-written" disabled={blocked || sending} onclick={() => void sendAll()}>Send {unsent.length} written</button>{/if}
        {#if !zoomedBoard}
          {#if repo}<div class="repo-heading"><a href={root} onclick={e => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); company(); }}>Company</a><span aria-hidden="true">/</span><h1>{repo}</h1></div>{/if}
          <Decisions bind:this={fullDecisions} fresh={spanning} archive={data} {data} {root} {open} {visit} {enter} repository={repo} push={connected && !showCompany && !repo && data.actor === 'commander' ? { endpoint, token } : undefined} />
          {#if !repo}<WorkSummary {data} {root} {open} zoom={zoomTo} />{/if}<Goals {data} {root} {open} zoom={zoomTo} {enter} {repo} />
          <Waiting {data} {root} {open} zoom={zoomTo} {enter} {repo} />
          {#if repository && data.actor === 'commander'}{#key repository.slug}<Releases {repository} sessions={data.sessions} {send} disabled={blocked} />{/key}{/if}{#if !repo || repository}<Products {repo} {data} {root} {open} zoom={zoomTo} {enter} />{/if}
          <Retro {data} {open} />
          {#if !main?.session}<Notice id="workspace-main-wait" tag="p" class="main-wait">The company lead has no active receiver. Your message stays on the board until an owner connects.</Notice>{/if}          {#if data.home?.stalled.main_receiver}<Notice id="workspace-main-receiver" tag="p" class="main-receiver" data-stall="main-receiver">Main cannot receive messages: {data.home.stalled.main_receiver.label}{#if data.home.stalled.main_receiver.detail}{` · ${data.home.stalled.main_receiver.detail}`}{/if}. {data.home.stalled.main_receiver.pending} {data.home.stalled.main_receiver.pending === 1 ? 'message waits' : 'messages wait'}. {data.home.stalled.main_receiver.action}.</Notice>{/if}
          {#if data.wip.full}<Notice id="workspace-wip-limit" tag="p" class="main-wait">WIP limit reached · Close a goal or raise the limit in settings.</Notice>{/if}
          {#if repo && !repository}<Notice id="workspace-repo-not-found" tag="p" class="scope">Not found: no repository is called {repo}. <button onclick={company}>Go to the company</button></Notice>{/if}
          <Promises {data} {open} />
          <Plots {data} {root} {open} zoom={zoomTo} {enter} {repo} {outbox} {upload} {loadImage} />
        {:else}
          <Zoom {data} {root} board={zoomedBoard} up={() => { if (repo && !scope) enter(repo); else company(); }} {selected} {open} {outbox} {upload} {loadImage} {connected} {pending} {busy} />
        {/if}
      {/if}
      {#if shown.actor === 'commander'}<ResponsePerformance {endpoint} {token} />{/if}</div></main>
    {#if filesRepo && data?.actor === 'commander'}<RepositoryFiles read={readerNav.open} {root} repo={filesRepo} {token} changes={data.files ?? undefined} onclose={() => filesRepo = ''} />{/if}{#if terminals.current && shown.overlord}<TerminalPanel page={shown.overlord} target={terminals.current} here={location.origin + address} onclose={() => terminals.close()} />{/if}
    {#if selectedThread && data}{#key selectedThread.id}<div class="under" inert={!!terminals.current}><ThreadPane recovery={recovery ? statusNotice : undefined} reading={reading?.thread === selected ? reading : undefined} refresh={(speculative) => { refreshAfterCommit = true; return refresh(speculative ? 'speculative' : 'confirm'); }} {data} available={conversationAvailable} observedSpeculatively={observedSpeculatively} {root} {token} {connected} {pending} {busy} here={location.origin + address} thread={selectedThread} {send} disabled={blocked} {outbox} {upload} {download} {loadImage} {loadEvidence} {close} {open} {visit} /></div>{/key}{/if}
    {#if showCompany && data}<SettingsModal {settings} syncNote="" desktop={wide} showPush={false} showTheme={false} onchange={updateSettings} onclose={() => showCompany = false}><div class="company-settings">{#if showNotice}{@render statusNotice()}{/if}<h3>Client release</h3><code>{release.version}</code>{#if !wide}<ViewportReading />{/if}{#if data.actor === 'commander'}<PushSettings {endpoint} {root} {token} overlord={data.overlord ?? undefined} />{/if}<h3>Appearance</h3><button onclick={cycleTheme}>Colour mode: {theme}</button><h3>Open goals (WIP)</h3><p>{data.wip.open_goals} open, limit {data.wip.max_open_goals}{data.wip.full ? ' · at the limit; new goals are paused' : ''}.</p>{#if data.actor === 'commander'}<form onsubmit={e => { e.preventDefault(); if (wipLimit !== undefined && wipReason.trim()) void release.saving(e.currentTarget, send({ operation: 'wip', limit: wipLimit, reason: wipReason })); }}><label>Limit (1 to 100)<input type="number" min="1" max="100" bind:value={wipLimit} required /></label><label>Reason<input type="text" placeholder="Why this limit" bind:value={wipReason} required maxlength="200" /></label><button disabled={blocked}>Save limit</button></form>{:else}<p class="muted">Only the commander changes the limit.</p>{/if}<h3>Daily retro</h3><p>Every {data.retro.time_kst} KST, every {data.retro.period_hours}h.</p>{#if data.actor === 'commander'}<form onsubmit={e => { e.preventDefault(); if (retroHour !== undefined && retroMinute !== undefined && retroPeriod !== undefined && retroReason.trim()) void release.saving(e.currentTarget, send({ operation: 'retro', hour: retroHour, minute: retroMinute, period_hours: retroPeriod, reason: retroReason })); }}><label>Hour KST (0 to 23)<input type="number" min="0" max="23" bind:value={retroHour} required /></label><label>Minute (0 to 59)<input type="number" min="0" max="59" bind:value={retroMinute} required /></label><label>Period hours (1 to 168)<input type="number" min="1" max="168" bind:value={retroPeriod} required /></label><label>Reason<input type="text" placeholder="Why this schedule" bind:value={retroReason} required maxlength="200" /></label><button disabled={blocked}>Save schedule</button></form>{:else}<p class="muted">Only the commander changes the schedule.</p>{/if}<h3>Seat loop</h3><p>{data.seat?.enabled ? 'On' : 'Off'}{data.seat?.skip.length ? `, skipping ${data.seat.skip.join(', ')}` : ''}{data.seat?.unknown_skip?.length ? ` (${data.seat.unknown_skip.join(', ')} names no known machine and skips nothing)` : ''}{data.seat?.reason ? `, last: ${data.seat.reason}` : ', never ticked'}.</p>{#if data.actor === 'commander'}<form onsubmit={e => { e.preventDefault(); if (seatReason.trim()) { void release.saving(e.currentTarget, send({ operation: 'seat_loop', enabled: seatOn, skip: seatSkip.split(',').map(s => s.trim()).filter(Boolean), reason: seatReason, expected: seatVersion }).then(ok => { if (ok) seatDirty = false; return ok; })); } }}><label>On<input type="checkbox" bind:checked={seatOn} oninput={() => { seatDirty = true; }} /></label><label>Skip CLIs (comma separated)<input type="text" placeholder="muse,opencode@MACHINE" title="CLI skips it on every machine, CLI@MACHINE on that machine only" bind:value={seatSkip} oninput={() => { seatDirty = true; }} /></label><label>Reason<input type="text" placeholder="Why this change" bind:value={seatReason} required maxlength="200" /></label><button disabled={blocked}>Save seat loop</button></form>{:else}<p class="muted">Only the commander changes the seat loop.</p>{/if}<details><summary>People &amp; responsibility</summary><p class="muted">Connected as {actorName(data, data.actor)}</p><h3>Company lead</h3><p>{main?.session ? actorName(data, main.session) : 'No active owner'}</p>{#if main}<p class="muted">{main.reason}</p><p class="muted">Binding {main.generation} · {main.sessions.length} enrolled sessions</p>{/if}<details><summary>Registered sessions</summary>{#each data.sessions as session}<p>{session.label} · {session.engine}</p><p class="muted"><code>{session.provider_session}</code></p>{/each}</details><details><summary>Standing and direct authority</summary>{#each data.commissions as c}<p>{c.role} · {c.revoked_at ? 'revoked' : 'active'} · {c.capabilities.join(', ')}</p><p class="muted">{c.reason}</p>{/each}{#each data.grants as grant}<p>{actorName(data, grant.session)} · <code>{grant.session}</code> · {grant.revoked_at ? 'revoked' : 'direct grant'}</p><p class="muted">{grant.reason}</p>{/each}</details></details><button onclick={disconnect}>Disconnect</button></div></SettingsModal>{/if}
    </div>
    {/key}
  {/if}
  {#if !keying && !panelCovered && (dock.pane || !covered) && dock.host === 'shell' && dock.current}<div class="keyboard">{@render dock.current.keys()}</div>{/if}
  {#if (!shown || keying) && showNotice}<div class="detached-notice">{@render statusNotice()}</div>{/if}
  {#if targetRefreshing && shown && !keying && !targetLoading}<Notice id="workspace-target-updating" tag="div" class="notice target-updating">Updating the conversation…</Notice>{:else if tapWaits}<Notice id="workspace-tap-loading" tag="div" class="notice target-updating">Loading…</Notice>{/if}
</div>
