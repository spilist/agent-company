<script lang="ts">
  import { actorName, addressOf, isControllerNotice, isLandingRecord, placeOf, threadTitle, type Comment, type Thread, type Workspace } from './workspace.ts';
  import { decisionOf, firstLine, handlingForTreatment, messageHandling, shortActor, type HandlingView } from './outcomes.ts';
  let { data, root, open }: { data: Workspace; root: string; open: (thread: string) => void } = $props();
  const when = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const contextOf = (thread: Thread, message: Comment) => {
    const question = decisionOf(data, message);
    return question ? `Decision · ${firstLine(question.body, 90)}` : `Reply · ${threadTitle(data, thread)}`;
  };
  /** Long session identifiers never reach a row: keep the name before the first hexadecimal run. */
  const shortName = (actor: string | null) => shortActor(actorName(data, actor));
  const same = (a: string, b: string) => { const [x, y] = [a, b].map(t => t.toLowerCase().replace(/[\s.。!?]+/g, '')); return !x || !y || x === y || y.startsWith(x) || x.startsWith(y); };
  const rank = { decision: 0, waiting: 1, work: 2, done: 3 } as const;
  type Standing = keyof typeof rank;
  const stands = (item: Item) => {
    const views = item.said.map(m => ({ m, h: messageHandling(data, m) }));
    const open = views.filter(v => !v.h.handled && !v.h.current.some(c => c.kind === 'work'));
    const working = views.filter(v => !v.h.handled && v.h.current.some(c => c.kind === 'work'));
    const standing: Standing = item.thread.status.needs_me ? 'decision' : open.length ? 'waiting' : working.length ? 'work' : 'done';
    const label = standing === 'decision' ? 'Needs your decision' : standing === 'waiting' ? (open.length > 1 ? `Awaiting reply · ${open.length}` : 'Awaiting reply') : standing === 'work' ? 'Work in progress' : 'Handled';
    const lead = (open[0] ?? working[0])?.m.body ?? '';
    const latest = views[0]?.h.current[0];
    return { standing, label, lead, latest, count: item.said.length };
  };
  const terminalRows = $derived((data.terminal?.statements ?? []).toSorted((a, b) => Date.parse(b.recorded_at) - Date.parse(a.recorded_at)));
  type Item = { id: string; thread: Thread; said: Comment[]; opened: boolean; latest?: Comment; latestAt: string; finished: boolean };
  const groups = $derived.by(() => {
    const threads = new Map(data.threads.map(t => [t.id, t]));
    const byThread = new Map<string, Comment[]>();
    for (const comment of data.comments) {
      if (comment.actor !== data.actor || isLandingRecord(comment)) continue;
      const thread = threads.get(comment.thread);
      if (!thread || (thread.opened_by_commander && isControllerNotice(comment))) continue;
      byThread.set(comment.thread, [...(byThread.get(comment.thread) ?? []), comment]);
    }
    const items = [...byThread.entries()].flatMap(([id, said]) => {
      const thread = threads.get(id)!;
      const comments = data.comments.filter(c => c.thread === id && !isLandingRecord(c) && !(thread.opened_by_commander && isControllerNotice(c)));
      const latest = comments.at(-1);
      const first = comments.find(c => c.actor !== 'controller' && !isLandingRecord(c));
      const opened = thread.opened_by_commander ?? first?.actor === data.actor;
      return [{
        id,
        thread,
        said: said.toReversed(),
        opened,
        latest,
        latestAt: latest?.recorded_at ?? said.at(-1)?.recorded_at ?? '',
        finished: thread.done === true && !thread.status.needs_me && thread.commander_share !== true,
      }];
    }).sort((a, b) => b.latestAt.localeCompare(a.latestAt));
    const order = (list: Item[]) => list.toSorted((a, b) => rank[stands(a).standing] - rank[stands(b).standing]);
    return {
      opened: order(items.filter(item => !item.finished && item.opened)),
      replies: order(items.filter(item => !item.finished && !item.opened)),
      finished: items.filter(item => item.finished),
    };
  });
</script>

{#snippet handlingRow(view: HandlingView, compact = false)}
  <p class="handling" data-handling={view.kind} data-tone={view.tone} data-handled={view.handled}>
    <span class="outcome-badge" data-outcome={view.kind} data-tone={view.tone}>{view.label}</span>
    {#if view.detail}<span class="handling-text">{#if view.actor}<strong class="who">{shortName(view.actor)}</strong> · {/if}{firstLine(view.detail, compact ? 90 : 140)}</span>{/if}
  </p>
{/snippet}

{#snippet said(item: (typeof groups.opened)[number], compact = false)}
  {#each compact ? item.said.slice(0, 1) : item.said as message (message.id)}
    {@const handling = messageHandling(data, message)}
    <div class="said" data-said={message.id} data-outcome={handling.current.map(o => o.kind).join(' ') || 'none'} data-handled={handling.handled}>
      <div class="said-line">
        <p>{firstLine(message.body, compact ? 100 : 180)}</p>
        {#if message.amended}<span class="edited">Edited</span>{/if}
      </div>
      {#each handling.current as view (view.key)}{@render handlingRow(view, compact)}{/each}
      {#if !handling.current.length}
        <p class="handling" data-handling="none" data-tone="open" data-handled="false"><span class="outcome-badge" data-outcome="none" data-tone="open">No outcome yet</span></p>
      {/if}
      {#each handling.earlier as view (view.key)}{@render handlingRow(view, compact)}{/each}
    </div>
  {/each}
{/snippet}

{#snippet card(item: (typeof groups.opened)[number], kind: 'opened' | 'reply' | 'finished', compact = false)}
  {@const st = stands(item)}
  {@const title = kind === 'reply' ? contextOf(item.thread, item.said[0]) : threadTitle(data, item.thread)}
  <article class="recent" data-recent={item.thread.id} data-kind={kind} data-standing={st.standing}>
    <details>
      <summary>
        <span class="title">
          <b class:context={kind === 'reply'}>{title}</b>
          <time datetime={item.latestAt}>{when.format(new Date(item.latestAt))}</time>
        </span>
        <span class="line">
          <span class="chip" data-standing={st.standing}>{st.label}</span>
          {#if st.lead && !same(st.lead, title)}<span class="lead">{firstLine(st.lead, 90)}</span>
          {:else if st.latest?.detail}<span class="lead">{#if st.latest.actor}<strong class="who">{shortName(st.latest.actor)}</strong> · {/if}{firstLine(st.latest.detail, 90)}</span>{/if}
          <span class="count" title="Your messages in this conversation">{st.count} said</span>
        </span>
      </summary>
      <div class="more">
        {#if kind === 'reply'}<span class="parent">{threadTitle(data, item.thread)}</span>{/if}
        {#if item.thread.status.label && item.thread.status.label !== 'Conversation'}<span class="standing" data-standing={item.thread.status.state}>{item.thread.status.label}</span>{/if}
        {@render said(item, compact)}
        <a class="open" href={addressOf(data, root, placeOf(data, item.thread), item.thread.id)} onclick={e => inside(e, () => open(item.thread.id))}>Open in conversation</a>
      </div>
    </details>
  </article>
{/snippet}

<section aria-label="Recent conversations" class="recent-view">
  <h2>Recent</h2>
  {#if !groups.opened.length && !groups.replies.length && !groups.finished.length && !terminalRows.length}<p class="muted">No messages from you yet.</p>{/if}
  {#if terminalRows.length}
    <section aria-label="Said in the terminal">
      <h3>Said in the terminal</h3>
      {#each terminalRows as row (`${row.session}:${row.event}`)}
        {@const view = handlingForTreatment(data, row.treatment)}
        <div class="terminal last recent" data-recent-terminal={row.event} data-handling={view.kind} data-handled={view.handled}>
          <span class="title"><b><i>Terminal</i> {firstLine(row.text, 110)}</b><time datetime={row.recorded_at}>{when.format(new Date(row.recorded_at))}</time></span>
          {@render handlingRow(view, true)}
        </div>
      {/each}
    </section>
  {/if}
  {#if groups.opened.length}
    <section aria-label="Conversations started by you"><h3>Started by you</h3>{#each groups.opened as item (item.id)}{@render card(item, 'opened')}{/each}</section>
  {/if}
  {#if groups.replies.length}
    <section aria-label="Replies and decisions"><h3>Replies and decisions</h3>{#each groups.replies as item (item.id)}{@render card(item, 'reply')}{/each}</section>
  {/if}
  {#if groups.finished.length}
    <details class="finished">
      <summary>{groups.finished.length} finished</summary>
      {#each groups.finished as item (item.id)}{@render card(item, 'finished', true)}{/each}
    </details>
  {/if}
</section>

<style>
  .recent-view h2 { margin: var(--g3) 0 0; padding: var(--g2) var(--g4); background: var(--row); font-size: var(--fs-ui); letter-spacing: .05em; text-transform: uppercase; color: var(--dim); }
  h3 { margin: 0; padding: var(--g3) var(--g4) var(--g1); font-size: var(--fs-meta); font-weight: 700; letter-spacing: .04em; color: var(--dim); }
  .recent { border-bottom: 1px solid var(--line); min-width: 0; }
  .recent[data-kind='reply'] { border-left: 3px solid var(--line-strong); }
  .recent[data-standing='decision'] { border-left: 3px solid var(--need); }
  .terminal { padding: var(--g2) var(--g4); display: grid; gap: var(--g1); overflow-wrap: anywhere; }
  .terminal i { font-style: normal; font-weight: 700; color: var(--dim); }
  details summary { list-style: none; cursor: pointer; display: grid; gap: var(--g1); padding: var(--g2) var(--g4); min-height: var(--tap); min-width: 0; }
  details summary::-webkit-details-marker { display: none; }
  details summary::marker { content: ''; }
  .recent details > summary::before { content: none; }
  .recent details > summary .count::after { content: ' ▾'; }
  .recent details[open] > summary .count::after { content: ' ▴'; }
  .more { display: grid; gap: var(--g2); padding: 0 var(--g4) var(--g3); min-width: 0; }
  .open { color: var(--fg); font-size: var(--fs-ui); text-decoration: underline; min-height: var(--tap); display: flex; align-items: center; }
  .title { display: flex; align-items: baseline; gap: var(--g2); justify-content: space-between; color: var(--fg); overflow-wrap: anywhere; }
  .title b { min-width: 0; font-family: var(--sans); font-weight: 700; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
  .title b.context { font-weight: 600; }
  .title time { flex: none; color: var(--dim); font-size: var(--fs-meta); white-space: nowrap; }
  .line { display: flex; align-items: baseline; gap: var(--g2); min-width: 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  .lead { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .who { font-weight: 600; max-width: 12ch; display: inline-block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; vertical-align: bottom; }
  .count { flex: none; margin-left: auto; color: var(--dim); font-size: var(--fs-meta); }
  .chip { flex: none; padding: 0 var(--g2); border-radius: var(--r-l); background: var(--row); font-size: var(--fs-meta); font-weight: 700; color: var(--fg); white-space: nowrap; }
  .chip[data-standing='decision'] { color: var(--need); background: var(--need-bg); }
  .chip[data-standing='done'] { color: var(--dim); background: transparent; font-weight: 400; padding-left: 0; }
  .parent { font-size: var(--fs-meta); color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .standing { font-size: var(--fs-meta); color: var(--fg-muted); overflow-wrap: anywhere; }
  .said { display: grid; gap: var(--g1); min-width: 0; }
  .said-line { display: flex; align-items: baseline; flex-wrap: wrap; gap: var(--g1) var(--g2); min-width: 0; }
  .said-line p { margin: 0; font-size: var(--fs-ui); line-height: 1.45; color: var(--fg); overflow-wrap: anywhere; min-width: 0; flex: 1 1 180px; }
  .edited { font-size: var(--fs-meta); color: var(--dim); font-weight: 600; }
  .handling { margin: 0; display: flex; align-items: baseline; flex-wrap: wrap; gap: var(--g1) var(--g2); min-width: 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  .handling-text { min-width: 0; flex: 1 1 160px; overflow-wrap: anywhere; line-height: 1.4; }
  .outcome-badge { flex: none; padding: 0 var(--g2); border-radius: var(--r-l); background: var(--row); font-size: var(--fs-meta); font-weight: 700; color: var(--fg); white-space: normal; max-width: 100%; overflow-wrap: anywhere; }
  .outcome-badge[data-outcome='none'], .outcome-badge[data-tone='earlier'] { color: var(--dim); font-weight: 400; background: transparent; }
  .outcome-badge[data-tone='earlier'] { text-decoration: line-through; }
  .outcome-badge[data-outcome='declined'], .outcome-badge[data-tone='declined'] { color: var(--need); background: var(--need-bg); }
  .outcome-badge[data-tone='decision'] { background: var(--row); color: var(--fg); }
  .handling[data-tone='earlier'] { color: var(--dim); }
  details.finished { margin: 0; }
  details.finished > summary { display: flex; padding: var(--g2) var(--g4); }
  details.finished > summary { align-items: center; color: var(--dim); font-size: var(--fs-ui); }
  .muted { margin: 0; padding: var(--g3) var(--g4); color: var(--dim); font-size: var(--fs-ui); }
</style>
