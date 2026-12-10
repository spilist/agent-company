<script lang="ts">
  import Squares from './Squares.svelte';
  import OverlordSidebar from './OverlordSidebar.svelte';
  import Decisions from './Decisions.svelte';
  import { addressOf, lastWords, stamp, threadTitle, placeOf, type Submit, type Target, type Whiteboard, type Workspace } from './workspace.ts';
  let { data, root, wide, zoomed, view, collapsed, menu, theme, cycleTheme, setView, toggle, zoomTo, open, send, disabled, visit, token, companyInfo }: { data: Workspace; root: string; token: string; wide: boolean; zoomed: string; view: 'boards' | 'recent' | 'links'; theme: string; cycleTheme: () => void; collapsed: boolean; menu: boolean; setView: (view: 'boards' | 'recent' | 'links') => void; toggle: () => void; zoomTo: (key: string) => void; open: (thread: string) => void; send: Submit; disabled: boolean; visit: (target: Target) => void; companyInfo: () => void } = $props();
  let mode = $state<'boards' | 'terminals'>('boards');
  let search = $state('');
  const q = $derived(search.trim().toLowerCase());
  const goal = (board: Whiteboard) => data.goals.find(g => `mission:${g.mission}` === board.key);
  const notes = (board: Whiteboard) => board.threads.flatMap(id => data.threads.filter(t => t.id === id));
  const text = (board: Whiteboard) => `${board.title} ${notes(board).map(t => `${threadTitle(data, t)} ${data.comments.filter(c => c.thread === t.id).map(c => `${c.body} ${c.amended?.original ?? ''}`).join(' ')}`).join(' ')}`.toLowerCase();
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
  <div class="board-entry"><a class="board" class:here={zoomed === board.key} aria-current={zoomed === board.key ? 'page' : undefined} href={addressOf(data, root, board.key)} onclick={e => inside(e, () => { setView('boards'); zoomTo(board.key); })}><span class="name">{#if needs(board)}<span class="needs" role="img" aria-label={`${needs(board)} need you`}>● </span>{/if}{#if goal(board)}<span class="number" aria-hidden="true">{data.goals.findIndex(g => g.mission === goal(board)!.mission) + 1}. </span>{/if}{board.title}</span>{#if goal(board)}<Squares squares={goal(board)!.work.flatMap(w => w.conditions.map(c => c.square))} /><span class="progress">{goal(board)!.work.flatMap(w => w.conditions).filter(c => c.square === 'met').length}/{goal(board)!.work.flatMap(w => w.conditions).length}</span>{/if}</a>
  {#if goal(board) && zoomed === board.key}{@const conditions = goal(board)!.work.flatMap(w => w.conditions)}<ul class="goal-conditions">{#each conditions.slice(0, 2) as condition}<li><Squares squares={[condition.square]} /><span>{condition.text}</span></li>{/each}</ul>{#if conditions.length > 2}<details class="more-conditions"><summary>{conditions.length - 2} more conditions</summary><ul class="goal-conditions">{#each conditions.slice(2) as condition}<li><Squares squares={[condition.square]} /><span>{condition.text}</span></li>{/each}</ul></details>{/if}{/if}</div>
{/snippet}

<nav class="side" class:collapsed class:menu aria-label="Whiteboards and decisions">
  {#if !collapsed || menu}
    <div class="find"><input aria-label="Find a conversation" placeholder="Find a conversation" bind:value={search} disabled={mode === 'terminals'} /></div>
    <div class="list">
      {#if mode === 'terminals'}
        {#if data.overlord}<OverlordSidebar endpoint={`${root.replace(/\/$/, "")}/api/sidebar`} page={data.overlord} {token} />{:else}<p class="muted">Terminal list unavailable.</p>{/if}
      {:else}
      {#if wide}<Decisions {data} {root} {send} {disabled} {open} {visit} />{/if}
      {#if q}
        {#if shown.length}<section aria-label="Matching boards"><h2>Matching boards</h2>{#each shown as board (board.key)}{@render row(board)}{/each}</section>{/if}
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
    <button class="narrow" aria-label="Boards and decisions" aria-pressed={menu} onclick={toggle}>☰{#if waiting}<sup>{waiting}</sup>{/if}</button>
    {#if data.overlord}<button aria-label={mode === 'boards' ? 'Show terminal sessions' : 'Show whiteboards'} title={mode === 'boards' ? 'Show terminal sessions' : 'Show whiteboards'} onclick={() => { mode = mode === 'boards' ? 'terminals' : 'boards'; if ((!wide && !menu) || (wide && collapsed)) toggle(); }}><svg aria-hidden="true" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d={mode === 'boards' ? 'm7 9 3 3-3 3m5 0h5' : 'M12 4v16M3 12h18'}/></svg></button>{:else}<button aria-label="Whiteboards" title="Whiteboards" onclick={() => { setView('boards'); zoomTo(''); }}><svg aria-hidden="true" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16M3 12h18"/></svg></button>{/if}
    <button aria-label="Recent" aria-pressed={mode === 'boards' && view === 'recent'} onclick={() => { mode = 'boards'; setView(view === 'recent' ? 'boards' : 'recent'); }}>↺</button>
    <button aria-label="Main links" aria-pressed={view === 'links'} onclick={() => setView(view === 'links' ? 'boards' : 'links')}>↗</button>
    <button aria-label="Settings" title="Settings" onclick={companyInfo}>⚙</button>
    <button class="wide" aria-label={collapsed ? 'Expand the sidebar' : 'Collapse the sidebar'} aria-pressed={collapsed} onclick={toggle}>{collapsed ? '▶' : '◀'}{#if collapsed && waiting}<sup>{waiting}</sup>{/if}</button>
  </div>
</nav>

<style>
  .side { display: flex; flex-direction: column; min-height: 0; min-width: 0; border-right: 1px solid var(--line-strong); background: var(--bg); }
  .find { padding: 8px 10px 4px; }
  .list { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; padding: 0 10px 10px; }
  h2 { margin: 12px 0 4px; font-size: var(--fs-ui); letter-spacing: .05em; text-transform: uppercase; color: var(--dim); }
  .board, .last { display: grid; gap: 2px 8px; align-items: baseline; padding: 6px 6px; min-height: 44px; text-decoration: none; overflow-wrap: anywhere; border-left: 3px solid transparent; }
  .board-entry { margin: 10px 0 18px; }
  .goal-conditions { font-family: var(--sans); list-style: none; margin: 2px 6px 0; padding: 0; display: grid; gap: 3px; font-size: var(--fs-ui); color: var(--fg-muted); }
  .goal-conditions li { display: grid; grid-template-columns: 1em minmax(0, 1fr); gap: 5px; overflow-wrap: anywhere; }
  .more-conditions { margin: 3px 6px; font: var(--fs-ui) var(--sans); }
  .board { grid-template-columns: minmax(0, 1fr) auto auto; }
  .progress { font-size: var(--fs-ui); white-space: nowrap; }
  .board :global(.squares) { max-width: 90px; justify-content: flex-end; }
  .here { border-left-color: var(--fg); font-weight: 700; background: var(--row); }
  .number { margin-right: .3em; }
  .name { font-family: var(--sans); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 700; }
  .needs { color: var(--need); }
  .last span { color: var(--dim); font-size: var(--fs-ui); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  details { margin-top: 10px; color: var(--dim); }
  .toolbar { display: flex; gap: 2px; padding: 4px; border-top: 1px solid var(--line-strong); }
  .toolbar button { background: none; min-width: var(--tap); min-height: var(--tap); font-size: var(--fs-title); border-radius: 0; }
  .toolbar svg { width: 22px; height: 22px; display: block; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; margin: auto; }
  .toolbar button[aria-pressed='true'] { box-shadow: inset 0 -3px 0 var(--fg); }
  .toolbar .wide { margin-left: auto; }
  sup { font-size: var(--fs-meta); color: var(--need); font-weight: 700; }
  .narrow { display: none; }
  @media (max-width: 899px) {
    .side { width: 44px; position: sticky; top: var(--workspace-top, 0px); height: calc(var(--visible-height, 100dvh) - var(--workspace-top, 0px)); }
    .side:not(.menu) .find, .side:not(.menu) .list { display: none; }
    .side:not(.menu) .toolbar { flex-direction: column; border-top: 0; margin-top: auto; }
    .side:not(.menu) .toolbar { padding: 4px 0; }
    .toolbar button { min-width: 42px; padding: 0; }
    .wide { display: none; }
    .narrow { display: inline-block; }
    .side.menu { position: fixed; inset: var(--workspace-top, 0px) 0 0; width: auto; z-index: 30; }
    .side.menu .toolbar { flex-direction: row; }
  }
  @media (min-width: 900px) { .side.collapsed { width: 52px; } .side.collapsed .toolbar { flex-direction: column; border-top: 0; } .side.collapsed .toolbar .wide { margin-left: 0; } }
</style>
