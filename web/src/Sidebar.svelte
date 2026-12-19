<script module lang="ts">
  export type RailPanel = 'Tokens' | 'Machines';
</script>

<script lang="ts">
  import { recent as showRecent } from './compose.generated.ts';
  import OverlordSidebar from './OverlordSidebar.svelte';
  import Machines from './Machines.svelte';
  import QuotaBar from '../../vendor/overlord/web/src/QuotaBar.svelte';
  import { parseQuotas, type Quotas } from '../../vendor/overlord/web/src/quotas';
  import { addressOf, isFirst, isLandingRecord, threadTitle, placeOf, type First, type Submit, type Target, type TerminalStatement, type Whiteboard, type Workspace } from './workspace.ts';
  // On a first read the messages are not here: Recent and the search of conversations wait for the full board, which `whole` asks for.
  let { whole, disclosure, data, root, wide, zoomed, view, collapsed, menu, theme, cycleTheme, setView, toggle, zoomTo, open, send, disabled, visit, token, companyInfo, mode, setMode, home }: { whole?: () => void; disclosure?: { active: RailPanel | undefined; toggle: (panel: RailPanel) => void }; data: First | Workspace; root: string; token: string; wide: boolean; zoomed: string; view: 'boards' | 'recent' | 'links'; theme: string; cycleTheme: () => void; collapsed: boolean; menu: boolean; setView: (view: 'boards' | 'recent' | 'links') => void; toggle: () => void; zoomTo: (key: string) => void; open: (thread: string) => void; send: Submit; disabled: boolean; visit: (target: Target) => void; companyInfo: () => void; mode: 'boards' | 'terminals'; setMode: (mode: 'boards' | 'terminals') => void; home: () => void } = $props();
  let search = $state('');
  const q = $derived(search.trim().toLowerCase());
  const goal = (board: Whiteboard) => data.goals.find(g => `mission:${g.mission}` === board.key);
  const notes = (board: Whiteboard) => board.threads.flatMap(id => data.threads.filter(t => t.id === id));
  const text = (board: Whiteboard) => `${board.title}`.toLowerCase();
  const shown = $derived(data.boards.list.filter(b => !q || text(b).includes(q)));
  const group = (kind: Whiteboard['kind'], finished = false) => shown.filter(b => b.kind === kind && !!goal(b)?.closed === finished);
  const needs = (board: Whiteboard) => notes(board).filter(t => t.status.needs_me).length;
  const when = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  const full = $derived(isFirst(data) ? undefined : data);
  const recent = $derived.by(() => {
    if (!full) return [];
    const threads = new Map(full.threads.map(t => [t.id, t]));
    const seen = new Set<string>();
    return full.comments.toReversed().flatMap(message => {
      const thread = threads.get(message.thread);
      if (!thread || isLandingRecord(message) || !showRecent(message.actor === full.actor, seen.has(thread.id))) return [];
      seen.add(thread.id);
      return [{ thread, message }];
    });
  });
  // Terminal speech has no thread: each statement stands alone beside the web posts, newest first.
  const terminalRows = $derived(full?.terminal?.statements ?? []);
  type Row = { at: string; web?: (typeof recent)[number]; terminal?: TerminalStatement };
  const merged = $derived(([
    ...recent.map((r): Row => ({ at: r.message.recorded_at, web: r })),
    ...terminalRows.map((t): Row => ({ at: t.recorded_at, terminal: t })),
  ]).toSorted((a, b) => Date.parse(b.at) - Date.parse(a.at)));
  const treated = (t: TerminalStatement) => t.treatment ? (t.treatment.kind === 'work' ? `Goal opened: ${t.treatment.title ?? t.treatment.reference}` : 'Main commissioned') : 'No goal linked';
  const matches = $derived(q && full ? full.threads.flatMap(thread => {
    const matched = full.comments.filter(c => c.thread === thread.id && !isLandingRecord(c)).flatMap(c => [c.body, c.amended?.original ?? '']).find(body => body.toLowerCase().includes(q));
    return matched || threadTitle(full, thread).toLowerCase().includes(q) ? [{ thread, matched }] : [];
  }) : []);
  const excerpt = (body: string) => {
    const start = Math.max(0, body.toLowerCase().indexOf(q) - 30);
    return `${start ? '…' : ''}${body.slice(start, start + 160)}`;
  };
  // On a phone the menu covers Links. A tap on Links must reveal it again.
  const linksActive = $derived(view === 'links' && (wide || !menu));
  function toggleLinks() {
    setMode('boards');
    setView(linksActive ? 'boards' : 'links');
    if (!wide && menu) toggle();
  }
  const expanded = $derived(wide ? !collapsed : menu);
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  let quotas = $state<Quotas | null>(null);
  let usage = $state(false);
  let quotaError = $state('');
  let terminalsHeading: HTMLHeadingElement | undefined = $state();
  $effect(() => {
    if (!data.overlord) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    async function poll() {
      let delay = 30000;
      try {
        const response = await fetch(`${root.replace(/\/$/, '')}/api/quotas`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(5000) });
        if (response.status === 403) { if (!stopped) { quotas = null; quotaError = 'not connected'; } return; }
        if (!response.ok) throw new Error('unavailable');
        const next = parseQuotas(await response.json());
        if (!stopped) { quotas = next; quotaError = ''; }
        const now = Date.now();
        let at = now + 600_000;
        for (const account of next.accounts) for (const w of account.windows) {
          if (w.resetsAt === null || w.resetsAt <= 0) continue;
          const ms = w.resetsAt * 1000;
          if (ms <= now) { at = Math.min(at, now + 60_000); } else at = Math.min(at, ms + 5000);
        }
        delay = Math.max(5000, at - now);
      } catch { if (!stopped) { quotaError = 'not connected'; } delay = 15000; }
      if (!stopped) timer = setTimeout(() => void poll(), delay);
    }
    void poll();
    return () => { stopped = true; if (timer) clearTimeout(timer); };
  });
  let quotaNow = $state(Date.now());
  $effect(() => {
    if (!data.overlord || !quotas) return;
    quotaNow = Date.now();
    const clock = setInterval(() => { quotaNow = Date.now(); }, 30_000);
    return () => clearInterval(clock);
  });
  $effect(() => { if (mode === 'terminals') terminalsHeading?.focus({ preventScroll: true }); });
</script>

{#snippet tokens()}
  {#if quotas && (quotas.accounts.length || quotas.sharedAccounts.length)}
    {#if quotaError}<p class="refresh">Tokens stale · refresh failed</p>{/if}
    <QuotaBar showOtherLimits snapshots={[quotas]} now={quotaNow} columns="min(35%, var(--width-quota-label)) repeat(4, minmax(0, 1fr))" />
  {:else if data.overlord}
    <p>Tokens: {quotas || quotaError ? 'not connected' : '…'}</p>
  {/if}
  {#if data.actor === 'commander'}
    <details bind:open={usage} ontoggle={e => { if (e.currentTarget.open && !full) whole?.(); }}>
      <summary>AC usage &amp; weekly change</summary>
      {#if usage}
        {#await import('./Usage.svelte') then module}
          <module.default {root} {token} {data} />
        {:catch}Usage unavailable.{/await}
      {/if}
    </details>
  {/if}
{/snippet}

{#snippet row(board: Whiteboard)}
  <div class="board-entry"><a class="board" class:here={zoomed === board.key} aria-current={zoomed === board.key ? 'page' : undefined} href={addressOf(data, root, board.key)} onclick={e => inside(e, () => { setView('boards'); zoomTo(board.key); })}><span class="name">{#if needs(board)}<span class="needs" role="img" aria-label={`${needs(board)} need you`}>● </span>{/if}{board.title}</span></a></div>
{/snippet}

<nav class="side" class:spanning={!!disclosure?.active} class:menu={!wide && menu} aria-label="Whiteboards">
  {#if wide}
    <button class="fold" aria-label={collapsed ? 'Expand the sidebar' : 'Collapse the sidebar'} title={collapsed ? 'Expand the sidebar' : 'Collapse the sidebar'} aria-expanded={expanded} onclick={toggle}><svg aria-hidden="true" viewBox="0 0 20 20"><path d={collapsed ? 'M7 4l6 6-6 6' : 'M13 4l-6 6 6 6'}/></svg></button>
  {/if}
  {#if expanded}
    <div class="panel">
    {#if mode === 'boards'}<div class="find"><input aria-label="Find a conversation" placeholder="Find a conversation" bind:value={search} oninput={() => { if (!full) whole?.(); }} /></div>{/if}
    <div class="list">
      {#if mode === 'terminals'}
        <h2 bind:this={terminalsHeading} tabindex="-1">Terminals</h2>
        {#if data.overlord}<OverlordSidebar machines={data.seat?.machines} endpoint={`${root.replace(/\/$/, "")}/api/sidebar`} page={data.overlord} {token} />{:else}<p class="muted">Terminal list unavailable.</p>{/if}
      {:else}
      {#if q}
        {#if shown.length}<section aria-label="Matching boards"><h2>Matching boards</h2>{#each shown as board (board.key)}{@render row(board)}{/each}</section>{/if}
        <section aria-label="Matching conversations"><h2>Matching conversations</h2>{#each matches as { thread, matched } (thread.id)}<a class="last" href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{threadTitle(data, thread)}</b>{#if matched}<span>{excerpt(matched)}</span>{/if}</a>{:else}<p class="muted">{full ? 'Nothing matches.' : 'Loading conversations…'}</p>{/each}</section>
      {:else if view === 'recent'}
        <section aria-label="Recent conversations"><h2>Recent</h2>{#each merged as item (item.web ? item.web.thread.id : `terminal:${item.terminal?.session}:${item.terminal?.event}`)}{#if item.web}{@const { thread, message } = item.web}<a class="last" data-recent={thread.id} href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{message.body.trim().slice(0, 140) || 'Attached image'}</b><span>{thread.done ? '✓ Done · ' : ''}{when.format(new Date(message.recorded_at))}</span></a>{:else}{@const t = item.terminal!}<div class="last terminal" data-recent-terminal={t.event}><b><i>Terminal</i> {t.text.trim().slice(0, 140) || 'Attached image'}</b><span>{when.format(new Date(t.recorded_at))} · {treated(t)}</span></div>{/if}{:else}<p class="muted">No messages from you yet.</p>{/each}{#if full?.terminal}<p class="muted" data-terminal-fresh>{full.terminal.read_through ? `Terminal words shown up to ${when.format(new Date(full.terminal.read_through))}.` : 'No terminal words loaded.'}{full.terminal.captured_later === null ? ' Newer ones could not be counted.' : full.terminal.captured_later ? ` ${full.terminal.captured_later} newer input${full.terminal.captured_later === 1 ? '' : 's'} not shown yet.` : ''}{full.terminal.unread.length ? ` Could not read ${full.terminal.unread.length} earlier main session${full.terminal.unread.length === 1 ? '' : 's'}.` : ''}</p>{/if}</section>
      {:else}
        {#each [['Goals', 'goal'], ['Areas', 'area'], ['Everything else', 'other']] as [name, kind] (kind)}{@const boards = group(kind as Whiteboard['kind'])}{#if boards.length}<section aria-label={name}><h2>{name}</h2>{#each boards as board (board.key)}{@render row(board)}{/each}</section>{/if}{/each}
        {#if group('goal', true).length}<details><summary>{group('goal', true).length} finished or cancelled</summary>{#each group('goal', true) as board (board.key)}{@render row(board)}{/each}</details>{/if}
      {/if}
      {/if}
    </div>
    </div>
  {/if}
  <div class="toolbar" role="toolbar" aria-label="Views">
    {#snippet control(name: RailPanel)}
      <button popovertarget={disclosure ? undefined : name} aria-expanded={disclosure ? disclosure.active === name : undefined}
        onmousedown={e => { if (disclosure) e.preventDefault(); }} onclick={() => disclosure?.toggle(name)}>
        {#if name === 'Tokens'}<span class="glyph" aria-hidden="true">%</span>
        {:else}<svg aria-hidden="true" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="13" rx="2"/><path d="M12 17v4m-5 0h10"/></svg>{/if}
        <span class="tab-label">{name}</span>
      </button>
    {/snippet}
    {#if data.overlord || data.actor === 'commander'}{@render control('Tokens')}{/if}
    {#if data.seat?.machines}{@render control('Machines')}{/if}
    <button class="home" class:needs={!!data.decisions?.length} aria-label="Home" title={data.decisions?.length ? 'Home · Decisions waiting' : 'Home'} onclick={home}><span aria-hidden="true" class="glyph">⌂</span><span class="tab-label">Home</span></button>
    <button class="narrow" aria-label="Boards and decisions" aria-pressed={menu && mode === 'boards' && view !== 'recent'} onclick={() => { if (menu && mode === 'boards' && view !== 'recent') { toggle(); } else { setMode('boards'); setView('boards'); if (!menu) toggle(); } }}><span aria-hidden="true" class="glyph">☰</span><span class="tab-label">Boards</span></button>
    {#if data.overlord}<button aria-label="Terminals" title="Terminals" aria-pressed={expanded && mode === 'terminals'} onclick={() => { setMode(expanded && mode === 'terminals' ? 'boards' : 'terminals'); if (!expanded) toggle(); }}><svg aria-hidden="true" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 9 3 3-3 3m5 0h5"/></svg><span class="tab-label">Terminals</span></button>{/if}
    <button aria-label="Recent" aria-pressed={expanded && mode === 'boards' && view === 'recent'} onclick={() => { search = ''; setView(expanded && mode === 'boards' && view === 'recent' ? 'boards' : 'recent'); setMode('boards'); if (!expanded) toggle(); }}><span aria-hidden="true" class="glyph">◷</span><span class="tab-label">Recent</span></button>
    <button aria-label="Links" aria-pressed={linksActive} onclick={toggleLinks}><span aria-hidden="true" class="glyph">↗</span><span class="tab-label">Links</span></button>
    <button aria-label="Settings" title="Settings" onclick={companyInfo}><span aria-hidden="true" class="glyph">⚙&#xFE0E;</span><span class="tab-label">Settings</span></button>
  </div>
  {#if !disclosure}
    {#if data.overlord || data.actor === 'commander'}<div class="display tokens" id="Tokens" popover="auto" role="status">{@render tokens()}</div>{/if}
    {#if data.seat?.machines}<div class="display" id="Machines" popover="auto"><Machines {data} {open} reach={`${root.replace(/\/$/, "")}/api/reach`} {token} /></div>{/if}
  {/if}
</nav>
{#if disclosure?.active}
  <div class="board-stack rail-row">
    {#if disclosure.active === 'Tokens'}<div class="display tokens" role="status">{@render tokens()}</div>
    {:else}<div class="display"><Machines {data} {open} reach={`${root.replace(/\/$/, "")}/api/reach`} {token} /></div>{/if}
  </div>
{/if}

<style>
  .fold { position: absolute; z-index: 5; bottom: 10px; right: -12px; display: grid; place-items: center; width: var(--width-fold); height: 30px; padding: 0; border: 1px solid var(--line-strong); border-radius: 50%; background: var(--bg); box-shadow: var(--popover-shadow); }
  .fold svg { width: var(--width-icon); height: 17px; stroke: currentColor; stroke-width: 2; fill: none; }
  .side { position: relative; display: flex; min-height: 0; min-width: 0; background: var(--bg); }
  .panel { border-right: 1px solid var(--line-strong); display: flex; flex-direction: column; min-width: 0; flex: 1; padding: var(--space-inset-top) var(--sr) var(--space-inset) 0; }
  .find { padding: var(--g3) var(--g4) var(--g1); }
  .display { max-height: 60dvh; overflow: auto; margin: 0; padding: 0; border-bottom: 1px solid var(--line); }
  .tokens details { padding: var(--g2) var(--g3); }
  .tokens summary { cursor: pointer; line-height: 20px; }
  .tokens p { margin: 0; padding: var(--g2) var(--g4); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); }
  .tokens .refresh, .tokens :global(.stale .name) { color: var(--err); }
  .tokens :global(.stale .label)::after { content: 'stale'; font-size: var(--fs-tag); color: var(--err); }
  .tokens :global(.label), .tokens :global(.window) { padding-right: 0; }
  .tokens :global(.window:has([aria-label="0% remaining"])) { color: var(--err); opacity: 1; font-weight: 700; }
  .list { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; padding: 0 0 var(--g4); }
  h2 { margin: var(--g3) 0 0; padding: var(--g2) var(--g4); background: var(--row); font-size: var(--fs-ui); letter-spacing: .05em; text-transform: uppercase; color: var(--dim); }
  .board, .last { display: grid; gap: var(--g0) var(--g3); align-items: baseline; padding: var(--g2) var(--g4); min-height: 44px; text-decoration: none; overflow-wrap: anywhere; }
  .board-entry { margin: 0 0 var(--g1); }
  .board { grid-template-columns: minmax(0, 1fr); }
  .here { box-shadow: inset 3px 0 var(--fg); font-weight: 700; background: var(--row); }
  .name { font-family: var(--sans); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 700; }
  .needs { color: var(--need); }
  .last.terminal span { white-space: normal; }
  .last.terminal i { font-style: normal; color: var(--dim); border: 1px solid var(--line-strong); border-radius: 3px; padding: 0 var(--g1); margin-right: var(--g1); font-size: var(--fs-ui); }
  .last span { color: var(--dim); font-size: var(--fs-ui); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  details { margin-top: var(--g1); color: var(--dim); }
  summary { padding: var(--g2) var(--g4); }
  .toolbar { order: -1; display: flex; flex-direction: column; gap: var(--g0); flex: 0 0 var(--rail); overflow-y: auto; padding: var(--space-top) 0 var(--space-safe) var(--sl); border-right: 1px solid var(--line); }
  .toolbar button { flex: none; background: none; min-height: var(--tap); border-radius: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: var(--space-hairline); padding: 0; }
  .home { margin-top: auto; }
  @media (min-width: 900px) { .toolbar { padding-bottom: var(--g12); } }
  .side.spanning { grid-row: 1 / 3; }
  .rail-row { grid-area: 1 / 2; z-index: 1; padding-block: var(--space-inset-top) 0; }
  .rail-row :global(.quotas), .rail-row :global(.machines) { padding-inline: 0; }
  .display[popover] { inset: calc(var(--app-top, 0px) + var(--st) + 4px) auto auto var(--rail); width: var(--width-tokens); background: var(--bg); color: var(--fg); border: 1px solid var(--line-strong); border-radius: var(--r); }
  .toolbar .glyph { display: block; font-size: var(--fs-title); line-height: 1.1; }
  .tab-label { display: block; font-size: 9px; line-height: 1.2; color: var(--dim); white-space: nowrap; }
  .toolbar button:is([aria-pressed='true'], [aria-expanded='true']) .tab-label { color: var(--fg); }
  .toolbar button[aria-expanded='true'] .tab-label { font-weight: 700; }
  .toolbar svg { width: var(--width-icon); height: 20px; display: block; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; margin: 0 auto; }
  .toolbar button[aria-pressed='true'] { box-shadow: inset var(--g0) 0 0 var(--fg); }
  .toolbar .narrow { display: none; }
  @media (max-width: 899px) {
    .tab-label { font-size: 8px; }
    .toolbar .narrow { display: flex; }
    .side:not(.menu) { height: calc(100% - var(--board-dock, 0px)); }
    :global(.frame:has(+ .keyboard)) .toolbar { padding-bottom: var(--g1); }
    .side.menu { position: absolute; inset: 0; z-index: 25; }
  }
  /* A field under 16px makes iOS zoom on focus and every later tap lands offset; the search box is no exception. */
  @media (max-width: 650px), (pointer: coarse) { .find input { font-size: var(--fs-input); } }
</style>
