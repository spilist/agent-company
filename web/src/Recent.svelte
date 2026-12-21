<script lang="ts">
  import Notice from './Notice.svelte';
  import { actorName, addressOf, isControllerNotice, isLandingRecord, messageOutcomes, outcomeLabel, placeOf, threadTitle, type Comment, type TerminalOutcome, type TerminalStatement, type Thread, type Workspace } from './workspace.ts';
  import { decisionOf, firstLine, messageHandling, messageOutcomeSummary, type HandlingView } from './outcomes.ts';
  let { data, root, open }: { data: Workspace; root: string; open: (thread: string) => void } = $props();
  const when = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const contextOf = (thread: Thread, message: Comment) => {
    const question = decisionOf(data, message);
    return question ? `Decision · ${firstLine(question.body, 90)}` : `Reply · ${threadTitle(data, thread)}`;
  };
  const terminalRows = $derived((data.terminal?.statements ?? []).toSorted((a, b) => Date.parse(b.recorded_at) - Date.parse(a.recorded_at)));
  const basis = (o: TerminalOutcome) => {
    const record = o.kind === 'commissioned' ? 'commission' :
      o.kind === 'request_reference' || o.kind === 'prior_reference' ? 'task' :
      o.kind === 'authority' || o.kind === 'mission_citation' || o.kind === 'work' ? 'goal' : 'record';
    const revision = o.revision === null ? '' : ` r${o.revision}`;
    return `${record} ${o.reference}${revision} @${o.snapshot.slice(0, 8)}`;
  };
  const outcome = (o: TerminalOutcome) => {
    const cite = ` (${basis(o)})`;
    if (o.verified === null) return 'Source snapshot not checked' + cite;
    if (!o.verified) return 'Source snapshot missing' + cite;
    switch (o.kind) {
      case 'commissioned': return 'Main commissioned' + cite;
      case 'authority': return `Goal under this delegation · ${o.title ?? o.reference}` + cite;
      case 'mission_citation':
      case 'work': return `Cited by a goal · ${o.title ?? o.reference}` + cite;
      case 'request_reference': return 'Task linked by the interpreter' + cite;
      case 'prior_reference': return 'Earlier task reference' + cite;
      default: return 'Unclassified reference' + cite;
    }
  };
  const treated = (t: TerminalStatement) => t.outcomes.length ? t.outcomes.map(outcome).join(' · ') : 'No outcome record found';
  const logs = $derived((data.terminal?.sessions ?? []).filter(r => r.log === 'changed' || r.log === 'unverified'));
  const groups = $derived.by(() => {
    const threads = new Map(data.threads.map(t => [t.id, t]));
    const relays = data.comments.flatMap(message => {
      const thread = threads.get(message.thread);
      if (!thread || !message.relay) return [];
      const owner = data.owed_replies?.find(r => r.comment === message.id)?.session;
      const outcomes = messageOutcomes(data, message.id);
      const digest = message.amended?.digest ?? message.source.snapshot;
      const current = outcomes.filter(o => o.digest === digest);
      const answer = current.findLast(o => o.kind === 'answered');
      const reply = answer && data.comments.find(c => c.thread === thread.id && c.id === answer.reference);
      const at = message.amended?.at ?? message.recorded_at;
      return [{ thread, message, relay: message.relay, owner, reply, at, summary: current.length ? [...new Set(current.map(o => outcomeLabel(o.kind)))].join(' · ') : outcomeLabel('none') }];
    }).sort((a, b) => b.at.localeCompare(a.at) || b.message.sequence - a.message.sequence);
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
    return {
      relays,
      opened: items.filter(item => !item.finished && item.opened),
      replies: items.filter(item => !item.finished && !item.opened),
      finished: items.filter(item => item.finished),
    };
  });
</script>

{#snippet handlingRow(view: HandlingView, compact = false)}
  <p class="handling" data-handling={view.kind} data-tone={view.tone} data-handled={view.handled}>
    <span class="outcome-badge" data-outcome={view.kind} data-tone={view.tone}>{view.label}</span>
    {#if view.detail}<span class="handling-text">{#if view.actor}<strong>{actorName(data, view.actor)}</strong> · {/if}{firstLine(view.detail, compact ? 90 : 140)}</span>{/if}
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
        <p class="handling" data-handling="none" data-tone="open" data-handled="false"><span class="outcome-badge" data-outcome="none" data-tone="open">{messageOutcomeSummary(data, message)}</span></p>
      {/if}
      {#each handling.earlier as view (view.key)}{@render handlingRow(view, compact)}{/each}
    </div>
  {/each}
{/snippet}

{#snippet card(item: (typeof groups.opened)[number], kind: 'opened' | 'reply' | 'finished', compact = false)}
  <article class="recent" data-recent={item.thread.id} data-kind={kind}>
    <a class="body" href={addressOf(data, root, placeOf(data, item.thread), item.thread.id)} onclick={e => inside(e, () => open(item.thread.id))}>
      <span class="title">
        {#if kind === 'reply'}<span class="context">{contextOf(item.thread, item.said[0])}</span>{:else}<b>{threadTitle(data, item.thread)}</b>{/if}
        <time datetime={item.latestAt}>{when.format(new Date(item.latestAt))}</time>
      </span>
      {#if !compact}
        {#if item.thread.status.label && item.thread.status.label !== 'Conversation'}<span class="standing" data-standing={item.thread.status.state}>{item.thread.status.label}</span>{/if}
        {#if kind === 'reply'}<span class="parent">{threadTitle(data, item.thread)}</span>{/if}
        {@render said(item)}
      {:else}
        {@render said(item, true)}
      {/if}
    </a>
  </article>
{/snippet}

<section aria-label="Recent conversations" class="recent-view">
  <h2>Recent</h2>
  {#if groups.relays.length}
    <section aria-label="Unverified relays">
      <h3>Unverified relays</h3>
      <p class="muted">Only received messages appear here. Sender identity and missing messages are unconfirmed.</p>
      {#each groups.relays as { thread, message, relay, owner, reply, at, summary } (message.id)}
        <article class="recent" data-relay={message.id}>
          <a class="body" href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}>
            <span class="title"><b>{relay.conversation} · {relay.event} · v{relay.revision}</b><time datetime={at}>{message.amended ? 'Edited · ' : ''}{when.format(new Date(at))}</time></span>
            <span class="quote">{relay.text}</span>
            <span class="standing">{actorName(data, message.actor)} · {owner ? `Reply due from ${actorName(data, owner)}` : summary}</span>
            {#if reply && !owner}<span class="response"><strong>{actorName(data, reply.actor)}</strong> · {firstLine(reply.body)}</span>{/if}
          </a>
        </article>
      {/each}
    </section>
  {/if}
  {#if !groups.relays.length && !groups.opened.length && !groups.replies.length && !groups.finished.length && !terminalRows.length}<p class="muted">No messages from you yet.</p>{/if}
  {#if terminalRows.length}
    <section aria-label="Said in the terminal"><h3>Said in the terminal</h3>{#each terminalRows as t (`${t.session}:${t.event}`)}<div class="last terminal recent" data-recent-terminal={t.event} data-outcomes={t.outcomes.length}><b><i>Terminal</i> {firstLine(t.text)}</b><span>{when.format(new Date(t.recorded_at))} · {treated(t)}</span></div>{/each}</section>
  {/if}
  {#if data.terminal}
    <Notice id="recent-terminal-freshness" class="muted" data-terminal-fresh>{data.terminal.read_through ? `Terminal words shown up to ${when.format(new Date(data.terminal.read_through))}.` : 'No terminal words loaded.'}{data.terminal.captured_later === null ? ' Newer ones could not be counted.' : data.terminal.captured_later ? ` ${data.terminal.captured_later} newer input${data.terminal.captured_later === 1 ? '' : 's'} not shown yet.` : ''}{data.terminal.unread.length ? ` Could not read ${data.terminal.unread.length} earlier main session${data.terminal.unread.length === 1 ? '' : 's'}.` : ''}{logs.some(r => r.log === 'changed') ? ' A terminal log changed after it was archived, so the archived words are shown until it is read again.' : ''}{logs.some(r => r.log === 'unverified') ? ' A terminal log could not be checked against the archive yet.' : ''}{terminalRows.length ? ' Outcomes come only from recorded goals and commissions that cite the exact words; answers, refusals and not-yet are not recorded for terminal words.' : ''}</Notice>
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
  .quote { white-space: pre-wrap; overflow-wrap: anywhere; font-size: var(--fs-ui); }
  .recent-view h2 { margin: var(--g3) 0 0; padding: var(--g2) var(--g4); background: var(--row); font-size: var(--fs-ui); letter-spacing: .05em; text-transform: uppercase; color: var(--dim); }
  h3 { margin: 0; padding: var(--g3) var(--g4) var(--g1); font-size: var(--fs-meta); font-weight: 700; letter-spacing: .04em; color: var(--dim); }
  .recent { padding: var(--g2) var(--g4); border-bottom: 1px solid var(--line); display: grid; gap: var(--g1); min-width: 0; }
  .terminal { display: grid; gap: var(--g1); overflow-wrap: anywhere; }
  .terminal i { font-style: normal; font-weight: 700; color: var(--dim); }
  .terminal span { font-size: var(--fs-meta); color: var(--dim); }
  .recent[data-kind='reply'] { border-left: 3px solid var(--line-strong); padding-left: var(--g3); }
  .body { display: grid; gap: var(--g1); text-decoration: none; color: var(--fg); min-width: 0; }
  .title { display: flex; align-items: baseline; gap: var(--g2); justify-content: space-between; color: var(--fg); min-height: var(--tap); overflow-wrap: anywhere; }
  .title b { min-width: 0; font-family: var(--sans); font-weight: 700; }
  .title time { order: 0; flex: none; color: var(--dim); font-size: var(--fs-meta); white-space: nowrap; }
  .context { font-size: var(--fs-ui); color: var(--fg-muted); overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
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
  details.finished summary { padding: var(--g2) var(--g4); min-height: var(--tap); display: flex; align-items: center; cursor: pointer; color: var(--dim); font-size: var(--fs-ui); }
  details.finished .recent { padding-top: 0; }
  .muted { margin: 0; padding: var(--g3) var(--g4); color: var(--dim); font-size: var(--fs-ui); }
</style>
