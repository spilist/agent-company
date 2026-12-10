<script lang="ts">
  import OverlordSidebar from './OverlordSidebar.svelte';
  import Decisions from './Decisions.svelte';
  import TerminalPartitionEditor from './TerminalPartitionEditor.svelte';
  import TerminalHistory from './TerminalHistory.svelte';
  import { addressOf, lastWords, stamp, threadTitle, placeOf, type Submit, type Target, type Whiteboard, type Workspace, type PartitionSpan } from './workspace.ts';
  let { data, root, wide, zoomed, view, collapsed, menu, theme, cycleTheme, setView, toggle, zoomTo, open, send, disabled, visit, token, companyInfo }: { data: Workspace; root: string; token: string; wide: boolean; zoomed: string; view: 'boards' | 'recent' | 'links'; theme: string; cycleTheme: () => void; collapsed: boolean; menu: boolean; setView: (view: 'boards' | 'recent' | 'links') => void; toggle: () => void; zoomTo: (key: string) => void; open: (thread: string) => void; send: Submit; disabled: boolean; visit: (target: Target) => void; companyInfo: () => void } = $props();
  let mode = $state<'boards' | 'terminals'>('boards');
  let search = $state('');
  const commander = $derived(data.actor === 'commander');
  let history = $state<{ thread: string; message: string; id: string; body: string; at: string }[]>([]);
  let historyTruncated = $state(false), historyError = $state(false);
  let terminal = $state<{ source: { session: string; event: string; snapshot: string }; time: string; text: string }[]>([]);
  let terminalState = $state(''), terminalReason = $state(''), terminalBefore = $state<number | null>(null), terminalOffset = $state<number | null>(null), terminalBinding = $state<number | null>(null), terminalSession = $state(''), terminalBusy = $state(false);
  let inputs = $state<{ id: number; session: string; binding: number; text: string; digest: string; partition: { id: string; digest: string; current: boolean; source_text: string; spans: PartitionSpan[] } | null }[]>([]), inputBefore = $state<number | null>(null), inputSession = $state(''), inputBinding = $state<number | null>(null), inputNextBinding = $state<number | null>(null);
  let inputState = $state(''), inputReason = $state(''), inputSkipped = $state(0), inputBusy = $state(false), inputPaged = $state(false);
  let openedInputs = $state<number[]>([]), historyRevision = $state(0);
  async function loadInputs(query: string, before: number | null, session: string, signal?: AbortSignal, binding: number | null = null, bindingBefore: number | null = null) {
    inputBusy = true;
    try {
      const params = new URLSearchParams({ q: query });
      if (before !== null) { params.set('before', String(before)); params.set('session', session); params.set('binding', String(binding)); }
      if (bindingBefore !== null) params.set('binding_before', String(bindingBefore));
      const response = await fetch(`${root.replace(/\/$/, '')}/api/terminal-inputs?${params}`, { headers: { Authorization: `Bearer ${token}` }, signal });
      if (!response.ok) throw new Error('search failed');
      const result = await response.json();
      if (search.trim() !== query) return;
      const appended = before !== null || bindingBefore !== null;
      const next = result.matches.map((input: typeof inputs[number]) => ({ ...input, session: result.session, binding: result.binding }));
      inputs = appended ? [...inputs, ...next.filter((input: typeof inputs[number]) => !inputs.some(existing => existing.id === input.id))] : next;
      inputBefore = result.next_before ?? null; inputSession = result.session ?? ''; inputState = result.state;
      inputBinding = result.binding ?? null; inputNextBinding = result.next_binding_before ?? null;
      inputReason = result.reason ?? ''; inputSkipped = (appended ? inputSkipped : 0) + (result.skipped_large ?? 0);
    } catch { if (!signal?.aborted) { inputState = 'unknown'; inputReason = 'Captured inputs could not be searched.'; } }
    finally { if (!signal?.aborted) inputBusy = false; }
  }
  async function refreshInput(input: typeof inputs[number]) {
    historyRevision += 1;
    try {
      const params = new URLSearchParams({ q: search.trim(), before: String(input.id + 1), session: input.session, binding: String(input.binding) });
      const response = await fetch(`${root.replace(/\/$/, '')}/api/terminal-inputs?${params}`, { headers: { Authorization: `Bearer ${token}` } });
      if (!response.ok) throw new Error('refresh failed');
      const result = await response.json();
      const updated = result.matches.find((row: typeof inputs[number]) => row.id === input.id);
      if (!updated) throw new Error('input unavailable');
      inputs = inputs.map(existing => existing.id === input.id ? { ...updated, session: input.session, binding: input.binding } : existing);
    } catch { inputReason = 'The input could not be refreshed; search it again.'; inputState = 'unknown'; }
  }
  $effect(() => {
    const query = search.trim();
    inputs = []; inputBefore = null; inputSession = ''; inputBinding = null; inputNextBinding = null; inputState = ''; inputReason = ''; inputSkipped = 0; inputBusy = false; inputPaged = false;
    if (!commander) return;
    const controller = new AbortController();
    const timer = setTimeout(() => void loadInputs(query, null, '', controller.signal), 200);
    const poll = setInterval(() => { if (!query && !inputPaged && !inputBusy && !openedInputs.length) void loadInputs(query, null, '', controller.signal); }, 10000);
    return () => { clearTimeout(timer); clearInterval(poll); controller.abort(); };
  });
  $effect(() => {
    const query = search.trim();
    history = []; historyTruncated = false; historyError = false;
    if (!query) return;
    const controller = new AbortController();
    const timer = setTimeout(async () => {
      try {
        const response = await fetch(`${root.replace(/\/$/, '')}/api/amendment-search?${new URLSearchParams({ q: query })}`, { headers: { Authorization: `Bearer ${token}` }, signal: controller.signal });
        if (!response.ok) throw new Error('search failed');
        const result = await response.json();
        history = result.matches; historyTruncated = result.truncated;
      } catch { if (!controller.signal.aborted) historyError = true; }
    }, 200);
    return () => { clearTimeout(timer); controller.abort(); };
  });
  async function loadTerminal(query: string, bindingBefore: number | null, binding: number | null, offset: number | null, signal?: AbortSignal) {
    terminalBusy = true;
    try {
      const params = new URLSearchParams({ q: query });
      if (bindingBefore !== null) params.set('binding_before', String(bindingBefore));
      if (offset !== null) { params.set('offset', String(offset)); params.set('binding', String(binding)); params.set('session', terminalSession); }
      const response = await fetch(`${root.replace(/\/$/, '')}/api/terminal-search?${params}`, { headers: { Authorization: `Bearer ${token}` }, signal });
      if (!response.ok) throw new Error('search failed');
      const result = await response.json();
      if (search.trim() !== query) return;
      const appended = bindingBefore !== null || offset !== null;
      const identity = (item: typeof terminal[number]) => `${item.source.session}:${item.source.event}:${item.source.snapshot}`;
      terminal = appended ? [...terminal, ...result.matches.filter((item: typeof terminal[number]) => !terminal.some(existing => identity(existing) === identity(item)))] : result.matches;
      terminalState = result.state; terminalReason = result.reason ?? ''; terminalBefore = result.next_binding_before ?? null; terminalOffset = result.next_offset ?? null; terminalBinding = result.binding ?? null; terminalSession = result.session ?? '';
    } catch { if (!signal?.aborted) { terminalState = 'unknown'; terminalReason = 'Terminal archive could not be searched.'; } }
    finally { if (!signal?.aborted) terminalBusy = false; }
  }
  $effect(() => {
    const query = search.trim();
    terminal = []; terminalState = ''; terminalReason = ''; terminalBefore = null; terminalOffset = null; terminalBinding = null; terminalSession = ''; terminalBusy = false;
    if (!query || !commander) return;
    const controller = new AbortController();
    const timer = setTimeout(() => void loadTerminal(query, null, null, null, controller.signal), 200);
    return () => { clearTimeout(timer); controller.abort(); };
  });
  const q = $derived(search.trim().toLowerCase());
  const goal = (board: Whiteboard) => data.goals.find(g => `mission:${g.mission}` === board.key);
  const notes = (board: Whiteboard) => board.threads.flatMap(id => data.threads.filter(t => t.id === id));
  const text = (board: Whiteboard) => `${board.title}`.toLowerCase();
  const shown = $derived(data.boards.list.filter(b => !q || text(b).includes(q)));
  const group = (kind: Whiteboard['kind'], finished = false) => shown.filter(b => b.kind === kind && !!goal(b)?.closed === finished);
  const needs = (board: Whiteboard) => notes(board).filter(t => t.status.needs_me).length;
  const recent = $derived(data.threads.map(t => ({ thread: t, said: lastWords(data, t) })).filter(r => r.said && (!q || `${threadTitle(data, r.thread)} ${r.said.line}`.toLowerCase().includes(q))).sort((a, b) => b.said!.at.localeCompare(a.said!.at)));
  const matches = $derived(q ? data.threads.flatMap(thread => {
    const matched = data.comments.filter(c => c.thread === thread.id).flatMap(c => [c.body, c.amended?.original ?? '']).find(body => body.toLowerCase().includes(q));
    return matched || threadTitle(data, thread).toLowerCase().includes(q) ? [{ thread, matched }] : [];
  }) : []);
  const excerpt = (body: string) => {
    const start = Math.max(0, body.toLowerCase().indexOf(q) - 30);
    return `${start ? '…' : ''}${body.slice(start, start + 160)}`;
  };
  const waiting = $derived(data.decisions?.length ?? 0);
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
</script>

{#snippet row(board: Whiteboard)}
  <div class="board-entry"><a class="board" class:here={zoomed === board.key} aria-current={zoomed === board.key ? 'page' : undefined} href={addressOf(data, root, board.key)} onclick={e => inside(e, () => { setView('boards'); zoomTo(board.key); })}><span class="name">{#if needs(board)}<span class="needs" role="img" aria-label={`${needs(board)} need you`}>● </span>{/if}{#if goal(board)}<span class="number" aria-hidden="true">{data.goals.findIndex(g => g.mission === goal(board)!.mission) + 1}. </span>{/if}{board.title}</span></a></div>
{/snippet}

<nav class="side" class:collapsed class:menu aria-label="Whiteboards and decisions">
  {#if !collapsed || menu}
    <div class="find"><input aria-label="Find a conversation" placeholder="Find a conversation" bind:value={search} disabled={mode === 'terminals'} /></div>
    <div class="list">
      {#if mode === 'terminals'}
        {#if data.overlord}<OverlordSidebar endpoint={`${root.replace(/\/$/, "")}/api/sidebar`} page={data.overlord} {token} />{:else}<p class="muted">Terminal list unavailable.</p>{/if}
      {:else}
      {#if wide}<div class="priority"><Decisions {data} {root} {send} {disabled} {open} {visit} /></div>{/if}
      {#if inputState}<section aria-label="Captured terminal inputs"><h2>Captured terminal inputs</h2><p class="muted">Automatically captured submissions. Sender, selected branch, and work association are unknown. Whether each was captured while its session was main is also unknown.</p>{#each inputs as input (input.id)}<details open={openedInputs.includes(input.id)} ontoggle={e => { openedInputs = e.currentTarget.open ? [...new Set([...openedInputs, input.id])] : openedInputs.filter(id => id !== input.id); }}><summary>{excerpt(input.text)}</summary><p class="revision">{input.text}</p><TerminalPartitionEditor {data} {input} session={input.session} {send} {disabled} saved={() => void refreshInput(input)} /></details>{/each}{#if inputSkipped}<p class="muted">{inputSkipped} oversized inputs could not be searched on the pages read.</p>{/if}{#if inputState === 'unknown'}<p class="muted">{inputReason}</p>{/if}{#if inputBefore !== null || inputNextBinding !== null}<button disabled={inputBusy} onclick={() => { inputPaged = true; void loadInputs(search.trim(), inputBefore, inputBefore !== null ? inputSession : '', undefined, inputBinding, inputBefore === null ? inputNextBinding : null); }}>Search earlier inputs</button>{/if}</section>{/if}
      {#if data.actor === 'commander'}<TerminalHistory {root} {token} {data} refresh={historyRevision} />{/if}
      {#if q}
        {#if shown.length}<section aria-label="Matching boards"><h2>Matching boards</h2>{#each shown as board (board.key)}{@render row(board)}{/each}</section>{/if}
        {#if history.length || historyTruncated || historyError}<section aria-label="Matching earlier revisions"><h2>Earlier revisions</h2>{#each history as match (match.id)}{@const thread = data.threads.find(t => t.id === match.thread)}{#if thread}<a class="last" href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{threadTitle(data, thread)}</b><span>Earlier revision · {stamp(match.at)} · {excerpt(match.body)}</span></a><details><summary>Read earlier revision</summary><p class="revision">{match.body}</p></details>{/if}{/each}{#if historyTruncated}<p class="muted">More matches exist; refine the search.</p>{/if}{#if historyError}<p class="muted">Earlier revisions could not be searched.</p>{/if}</section>{/if}
        {#if terminal.length || terminalBefore !== null || terminalOffset !== null || terminalState === 'unknown' || terminalState === 'partial'}<section aria-label="Terminal archive observations"><h2>Terminal archive</h2><p class="muted">Archived recorded main-session messages; work association, selected branch and time within the main appointment are unknown.</p>{#each terminal as match (`${match.source.session}:${match.source.event}:${match.source.snapshot}`)}<details><summary>{stamp(match.time)} · {excerpt(match.text)}</summary><p class="revision">{match.text}</p><p class="revision"><code>{match.source.session} / {match.source.event} / {match.source.snapshot}</code></p></details>{/each}{#if terminalBefore !== null || terminalOffset !== null}<button disabled={terminalBusy} onclick={() => void loadTerminal(search.trim(), terminalOffset === null ? terminalBefore : null, terminalBinding, terminalOffset)}>Search earlier archive</button>{/if}{#if terminalState === 'unknown' || terminalState === 'partial'}<p class="muted">{terminalReason || 'Some archive observations could not be verified.'}</p>{/if}</section>{/if}
        <section aria-label="Matching conversations"><h2>Matching conversations</h2>{#each matches as { thread, matched } (thread.id)}<a class="last" href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{threadTitle(data, thread)}</b>{#if matched}<span>{excerpt(matched)}</span>{/if}</a>{:else}<p class="muted">Nothing matches.</p>{/each}</section>
      {:else if view === 'recent'}
        <section aria-label="Recent conversations"><h2>Recent</h2>{#each recent as { thread, said } (thread.id)}<a class="last" data-recent={thread.id} href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{threadTitle(data, thread)}</b><span>{said!.who} · {stamp(said!.at)}: {said!.line}</span></a>{:else}<p class="muted">Nothing matches.</p>{/each}</section>
      {:else}
        {#each [['Goals', 'goal'], ['Areas', 'area'], ['Everything else', 'other']] as [name, kind] (kind)}{@const boards = group(kind as Whiteboard['kind'])}{#if boards.length}<section aria-label={name}><h2>{name}</h2>{#each boards as board (board.key)}{@render row(board)}{/each}</section>{/if}{/each}
        {#if group('goal', true).length}<details><summary>{group('goal', true).length} finished or cancelled</summary>{#each group('goal', true) as board (board.key)}{@render row(board)}{/each}</details>{/if}
      {/if}
      {/if}
    </div>
  {/if}
  <div class="toolbar" role="toolbar" aria-label="Views">
    <button class="narrow" aria-label="Boards and decisions" aria-pressed={menu} onclick={toggle}>☰</button>
    {#if data.overlord}<button aria-label={mode === 'boards' ? 'Show terminal sessions' : 'Show whiteboards'} title={mode === 'boards' ? 'Show terminal sessions' : 'Show whiteboards'} onclick={() => { mode = mode === 'boards' ? 'terminals' : 'boards'; if ((!wide && !menu) || (wide && collapsed)) toggle(); }}><svg aria-hidden="true" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d={mode === 'boards' ? 'm7 9 3 3-3 3m5 0h5' : 'M12 4v16M3 12h18'}/></svg></button>{:else}<button aria-label="Whiteboards" title="Whiteboards" onclick={() => { setView('boards'); zoomTo(''); }}><svg aria-hidden="true" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16M3 12h18"/></svg></button>{/if}
    <button aria-label="Recent" aria-pressed={mode === 'boards' && view === 'recent'} onclick={() => { mode = 'boards'; setView(view === 'recent' ? 'boards' : 'recent'); }}>↺</button>
    <button aria-label="Main links" aria-pressed={view === 'links'} onclick={() => setView(view === 'links' ? 'boards' : 'links')}>↗</button>
    <button aria-label="Settings" title="Settings" onclick={companyInfo}>⚙</button>
    <button class="wide" aria-label={collapsed ? 'Expand the sidebar' : 'Collapse the sidebar'} aria-pressed={collapsed} onclick={toggle}>{collapsed ? '▶' : '◀'}</button>
    {#if waiting}<span class="waiting-badge" role="img" aria-label={`${waiting} waiting`}>{waiting}</span>{/if}
  </div>
</nav>

<style>
  .side { display: flex; flex-direction: column; min-height: 0; min-width: 0; border-right: 1px solid var(--line-strong); background: var(--bg); }
  .find { padding: 8px 10px 4px; }
  .list { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; padding: 0 0 10px; }
  .priority { padding: 0 10px; }
  h2 { margin: 8px 0 0; padding: 5px 10px; background: var(--row); font-size: var(--fs-ui); letter-spacing: .05em; text-transform: uppercase; color: var(--dim); }
  .board, .last { display: grid; gap: 2px 8px; align-items: baseline; padding: 6px 10px; min-height: 44px; text-decoration: none; overflow-wrap: anywhere; }
  .board-entry { margin: 0 0 4px; }
  .board { grid-template-columns: minmax(0, 1fr); }
  .revision { white-space: pre-wrap; overflow-wrap: anywhere; margin: 4px 10px 10px; }
  .goal-conditions { font-family: var(--sans); list-style: none; margin: 0 10px 4px; padding: 0; display: grid; gap: 3px; font-size: var(--fs-ui); color: var(--fg-muted); }
  .goal-conditions li { display: grid; grid-template-columns: 1em minmax(0, 1fr); gap: 5px; overflow-wrap: anywhere; }
  .goal-conditions li span:last-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .here { box-shadow: inset 3px 0 var(--fg); font-weight: 700; background: var(--row); }
  .number { margin-right: .3em; }
  .name { font-family: var(--sans); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 700; }
  .needs { color: var(--need); }
  .last span { color: var(--dim); font-size: var(--fs-ui); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  details { margin-top: 4px; color: var(--dim); }
  summary { padding: 5px 10px; }
  .toolbar { display: flex; gap: 2px; padding: 4px; border-top: 1px solid var(--line-strong); background: var(--bg); }
  .toolbar button { background: none; min-width: var(--tap); min-height: var(--tap); font-size: var(--fs-title); border-radius: 0; }
  .toolbar svg { width: 22px; height: 22px; display: block; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; margin: auto; }
  .toolbar button[aria-pressed='true'] { box-shadow: inset 0 -3px 0 var(--fg); }
  .toolbar .wide { margin-left: auto; }
  .waiting-badge { font-size: var(--fs-meta); color: var(--need); font-weight: 700; align-self: center; margin-left: 4px; }
  .narrow { display: none; }
  @media (max-width: 899px) {
    .side { width: 46px; position: sticky; top: var(--workspace-top, 0px); height: calc(var(--visible-height, 100dvh) - var(--workspace-top, 0px)); }
    .side:not(.menu) .find, .side:not(.menu) .list { display: none; }
    .side:not(.menu) .toolbar { flex-direction: column; border-top: 0; margin-top: auto; }
    .side:not(.menu) .toolbar { padding: 4px 0; }
    .toolbar button { min-width: var(--tap); padding: 0; }
    .wide { display: none; }
    .narrow { display: inline-block; }
    .side.menu { position: fixed; top: var(--workspace-top, 0px); bottom: var(--keyboard, 0px); left: 0; right: 0; width: auto; height: auto; z-index: 30; }
    .side.menu .toolbar { flex-direction: row; }
  }
  @media (min-width: 900px) { .side.collapsed { width: 52px; } .side.collapsed .toolbar { flex-direction: column; border-top: 0; } .side.collapsed .toolbar .wide { margin-left: 0; } }
  /* A field under 16px makes iOS zoom on focus and every later tap lands offset; the search box is no exception. */
  @media (max-width: 650px), (pointer: coarse) { .find input { font-size: var(--fs-input); } }
</style>
