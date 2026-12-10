<script lang="ts">
  import { onMount } from 'svelte';
  import InputStatus from './InputStatus.svelte';
  import Composer from './Composer.svelte';
  import { inputStatus, written } from './input-status.ts';
  import { actorName, contextOf, frameOf, lastWords, stamp, targetKey, threadTitle, type Board, type ImageRef, type Outbox, type SavedSubmission, type Workspace } from './workspace.ts';
  let { data, board, selected, open, compose, outbox, upload, loadImage, connected, pending, busy }: { data: Workspace; connected: boolean; pending: SavedSubmission | null; busy: boolean; board: Board; selected: string; open: (id: string) => void; compose: (board: Board) => void; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string> } = $props();
  let canvasWidth = $state(534);
  const columns = $derived(Math.max(1, Math.floor((canvasWidth + 8) / 246)));
  let positions = $state<Record<string, { x: number; y: number }>>({});
  let loaded = $state(false);
  let composing = $state(false);
  let moved = false;
  const context = $derived(`board.${targetKey(board.target)}`);
  const kept = (thread: string) => outbox.items.filter(item => item.command.thread === thread).length;
  const holding = $derived(outbox.items.some(item => contextOf(item.command) === context));
  const drafting = $derived(composing || holding);
  // The input stays open while the board holds something written; the button then leads to it.
  function startNote() { composing = holding || !drafting; compose(board); if (composing) if (!matchMedia('(pointer: coarse)').matches) requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>(`[data-board="${CSS.escape(board.key)}"] textarea[aria-label="New post-it"]`)?.focus()); }
  let drag: { id: string; x: number; y: number; startX: number; startY: number } | null = null;
  const layout = $derived.by(() => {
    const placed: Record<string, { x: number; y: number; height: number }> = {};
    const occupied: { x: number; y: number; height: number }[] = [];
    for (const thread of board.threads) {
      const saved = positions[thread.id];
      if (saved) {
        const item = { x: Math.max(0, Math.min(saved.x, canvasWidth - 238)), y: saved.y, height: 216 };
        while (true) {
          const collisions = occupied.filter(other => item.x < other.x + 238 && item.x + 238 > other.x && item.y < other.y + other.height && item.y + item.height > other.y);
          if (!collisions.length) break;
          item.y = Math.max(...collisions.map(other => other.y + other.height + 12));
        }
        placed[thread.id] = item; occupied.push(item);
      }
    }
    for (const [index, thread] of board.threads.entries()) {
      if (placed[thread.id]) continue;
      const status = inputStatus(data, thread);
      const local = pending?.actor === data.actor && pending.input.command.operation === 'comment' && pending.input.command.thread === thread.id;
      const recent = data.comments.filter(c => c.thread === thread.id).at(-1);
      const title = threadTitle(data, thread);
      const hasDetail = !!thread.interpretation || (!!recent && (recent.body.trim().replace(/\s+/g, ' ') !== title || Array.from(title).length > 24));
      const height = local || kept(thread.id) || (status?.label.length ?? 0) > 44 || hasDetail ? 216 : 140;
      const x = (index % columns) * 246; let y = 0;
      while (true) {
        const collisions = occupied.filter(other => x < other.x + 238 && x + 238 > other.x && y < other.y + other.height && y + height > other.y);
        if (!collisions.length) break;
        y = Math.max(...collisions.map(other => other.y + other.height + 12));
      }
      const item = { x, y, height }; placed[thread.id] = item; occupied.push(item);
    }
    return placed;
  });
  const height = $derived(Math.max(140, ...Object.values(layout).map(item => item.y + item.height + 8)));
  onMount(() => {
    try { positions = JSON.parse(localStorage.getItem(`ac.board.${board.key}`) ?? '{}'); } catch { /* @recovery Layout is disposable; sources stay on the board. */ }
    composing = !!localStorage.getItem(`ac.compose.${context}`);
    loaded = true;
  });
  $effect(() => { if (loaded) localStorage.setItem(`ac.board.${board.key}`, JSON.stringify(positions)); });
  function begin(event: PointerEvent, id: string, index: number) {
    if (innerWidth < 650) return;
    event.preventDefault();
    moved = false;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    drag = { id, x: event.clientX, y: event.clientY, startX: layout[id]?.x ?? (index % columns) * 246, startY: layout[id]?.y ?? 0 };
  }
  function move(event: PointerEvent) {
    if (!drag) return;
    moved = moved || Math.abs(event.clientX - drag.x) + Math.abs(event.clientY - drag.y) > 4;
    positions[drag.id] = { x: Math.max(0, Math.min(Math.max(0, canvasWidth - 238), drag.startX + event.clientX - drag.x)), y: Math.max(0, Math.min(5000, drag.startY + event.clientY - drag.y)) };
  }
</script>

<section class="board" aria-label={`${board.title} whiteboard`} data-board={board.key}>
  <div class="board-heading"><div><span class="kind">{board.target.kind === 'main' ? 'COMPANY' : board.target.kind === 'mission' ? 'GOAL' : board.target.kind.toUpperCase()}</span><h2>{board.title}</h2></div><button class="add" aria-label={`New post-it on ${board.title}`} aria-expanded={drafting} onclick={startNote}>＋ New post-it</button></div>
  <div class="board-line"><span>{board.threads.length} {board.threads.length === 1 ? 'conversation' : 'conversations'}</span></div>
  {#if drafting}<div class="new-note"><Composer {context} thread={null} target={board.target} {outbox} {upload} {loadImage} label="New post-it" placeholder={`A new post-it on ${board.title}…`} wrote={() => composing = false} /></div>{/if}
  <div class="notes" bind:clientWidth={canvasWidth} style:height={`${height}px`}>
    {#each board.threads as thread, index (thread.id)}
      {@const frame = frameOf(data, thread)}
      {@const title = threadTitle(data, thread)}
      {@const messages = data.comments.filter(c => c.thread === thread.id)}
      {@const recent = messages.at(-1)}
      {@const normalized = recent?.body.trim().replace(/\s+/g, ' ') ?? ''}
      {@const rawPrefix = Array.from(title).slice(0, 24).join('')}
      {@const wordBreak = rawPrefix.lastIndexOf(' ')}
      {@const titlePrefix = rawPrefix.length < title.length && wordBreak >= 12 ? rawPrefix.slice(0, wordBreak) : rawPrefix}
      {@const continuation = !frame && messages.length === 1 && normalized.startsWith(title) && normalized.length > titlePrefix.length}
      {@const shortTitle = continuation && titlePrefix.length < title.length ? `${titlePrefix}…` : title}
      {@const said = lastWords(data, thread)}
      {@const preview = continuation ? `…${normalized.slice(titlePrefix.length)}` : said ? `${said.who} · ${stamp(said.at)}: ${said.line}` : ''}
      {@const item = layout[thread.id]}
      {@const sharedQuestion = data.questions.find(q => q.thread === thread.id && q.state !== 'answered' && q.state !== 'superseded' && q.affects.length)}
      <article class="note" class:chosen={selected === thread.id} class:needs-attention={thread.status.needs_me} data-thread={thread.id} data-kind={board.target.kind} style:left={`${item.x}px`} style:top={`${item.y}px`} style:height={`${item.height}px`}>
        <div class="note-top"><span class="status">{thread.status.label}</span><button class="grip" aria-label={`Move ${threadTitle(data, thread)}`} onpointerdown={e => begin(e, thread.id, index)} onpointermove={move} onpointerup={() => drag = null} onpointercancel={() => drag = null} onclick={() => { if (moved) { moved = false; return; } positions[thread.id] = { x: item.x === 0 ? 246 : 0, y: item.y }; }}>⠿</button></div>
        <button class="note-content" aria-label={`Open conversation: ${threadTitle(data, thread)}`} aria-pressed={selected === thread.id} onclick={() => open(thread.id)}>
          <h3>{shortTitle}</h3>
          <InputStatus {data} {thread} {connected} {pending} {busy} compact />
          <div class="kept-slot">{#if kept(thread.id)}<p class="kept">{kept(thread.id)} {written.toLowerCase()}</p>{/if}</div>
          {#if sharedQuestion}<p class="affected">Shared choice · {sharedQuestion.affects.length} affected · inspect ↗</p>{/if}
          {#if frame || continuation || (recent && normalized !== title)}<p class="summary">{preview}</p>{/if}
            {#if frame}<p class="next"><span>{thread.interpretation?.current ? 'NEXT' : 'EARLIER INTERPRETATION'}</span> {frame.next}</p>{/if}
          <div class="note-foot"><span>{actorName(data, thread.session)}</span><span>{thread.coverage.count} ↗</span></div>
        </button>
      </article>
    {/each}
    {#if !board.threads.length && !drafting}<button class="empty-board" onclick={startNote}><strong>No conversations yet.</strong><span>Start a conversation on this board.</span><span class="empty-action">Write a message ↗</span></button>{/if}
  </div>
</section>

<style>
  .board { width: 100%; max-width: 100%; flex: 0 0 auto; }
  .board-heading { display: flex; gap: var(--g5); justify-content: space-between; align-items: center; padding: 4px 4px 4px 10px; background: var(--row); }.board-heading > div { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g3); min-width: 0; }.kind { font-size: var(--fs-tag); letter-spacing: .05em; color: var(--dim); }.board-heading h2 { margin: 0; font-size: var(--fs-body); font-weight: 700; letter-spacing: .03em; line-height: 1.4; overflow-wrap: anywhere; }.add { font-size: var(--fs-ui); white-space: nowrap; color: var(--fg); text-decoration: underline; }.new-note { margin: 0 0 10px; border: 1px dashed var(--line-strong); border-radius: var(--r-l); overflow: hidden; }.new-note :global(.composer) { border-top: 0; }.kept { margin: 2px 0; font-size: var(--fs-ui); font-weight: 600; color: var(--fg); text-decoration: underline; flex-shrink: 0; }
  .kept-slot { min-height: 1.4em; }
  .board-line { margin: 4px 0 10px; padding: 0 10px 6px; border-bottom: 1px solid var(--line); color: var(--dim); font-size: var(--fs-ui); }.notes { position: relative; min-height: 320px; }
  .note { position: absolute; width: 238px; padding: 8px 10px; background: var(--surface); border: 1px solid var(--line-strong); border-radius: 1px; box-shadow: 2px 3px 5px oklch(0 0 0 / .22); overflow: hidden; }.note.needs-attention { border-left: 5px solid var(--need); background: var(--need-bg); }.chosen { background: var(--row); outline: 2px solid var(--fg); outline-offset: 2px; }
  .note-top { display: flex; justify-content: space-between; align-items: center; min-height: 22px; }.status { color: var(--fg-muted); font-size: var(--fs-meta); line-height: 15px; padding: 0 6px; border: 1px solid var(--line-strong); border-radius: var(--r-l); }.needs-attention .status { color: var(--need); border-color: var(--need); font-weight: 600; }.grip { background: transparent; padding: 2px 4px; color: var(--dim); cursor: grab; touch-action: none; }
  .note-content { display: flex; flex-direction: column; width: 100%; height: calc(100% - 22px); overflow: auto; padding: 0; background: transparent; text-align: left; border-radius: 0; color: var(--fg); }.note-content:hover { background: transparent; }.note:has(.note-content:hover) { border-color: var(--line-strong); }
  h3 { flex-shrink: 0; margin: 4px 0; font-size: var(--fs-body); font-weight: 700; line-height: 1.4; color: var(--fg); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }.summary { margin: 4px 0; font: var(--fs-ui)/1.45 var(--sans); color: var(--fg-muted); display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }.affected { margin: 3px 0; font-size: var(--fs-ui); color: var(--need); }.next { margin: 5px 0 0; font-size: var(--fs-ui); color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }.next span { font-size: var(--fs-tag); font-weight: 700; letter-spacing: .05em; }.note-foot { display: flex; width: 100%; justify-content: space-between; gap: var(--g4); margin-top: auto; padding-top: 6px; font-size: var(--fs-ui); color: var(--dim); }.note-foot span:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .empty-board { width: 100%; min-height: 120px; border: 1px dashed var(--line-strong); background: none; display: flex; flex-direction: column; align-items: flex-start; justify-content: center; gap: var(--g1); padding: 12px; color: var(--dim); font-size: var(--fs-body); text-align: left; }.empty-board strong { color: var(--fg); }.empty-action { margin-top: 4px; color: var(--fg); text-decoration: underline; }
  @media (max-width: 650px), (pointer: coarse) { .add { min-height: var(--tap); } }
  @media (max-width: 650px) { .board { width: 100%; }.notes { display: grid; gap: var(--g4); height: auto !important; padding-bottom: 4px; }.note { position: static; width: 100%; min-height: 130px; height: auto !important; }.grip { display: none; } }
</style>
