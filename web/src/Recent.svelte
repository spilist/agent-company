<script lang="ts">
  import { boardKeyOf } from './boardScope.ts';
  import { STATES, taskState } from './goals.ts';
  import { oneLine } from './messageText.ts';
  import Notice from './Notice.svelte';
  import { actorName, addressOf, clock, inside, stamp, type First, type Said, type Workspace } from './workspace.ts';
  let { data, root, open, failed }: { failed: boolean; data: First | Workspace; root: string; open: (thread: string, answer?: string) => void } = $props();
  const line = (text: string) => oneLine(text) || 'Attached image';
  const ENDS: Record<string, string> = { accepted: 'Accepted', cancelled: 'Cancelled' };
  function doing(work: NonNullable<Said['work']>) {
    const words = work.map(w => { const [state, word] = taskState(data, w); return ENDS[w.phase] ?? (work.length === 1 || word === 'Unknown' ? word : STATES.find(one => one[0] === state)![1]); });
    if (new Set(words).size === 1 && (work.length === 1 || words[0] === 'Accepted')) return words[0];
    return [...STATES.map(([, word]) => word), 'Unknown', ...Object.values(ENDS)].map(word => [words.filter(one => one === word).length, word.toLowerCase()]).filter(([n]) => n).map(count => count.join(' ')).join(', ');
  }
  function now(row: Said) {
    const promises = (data.home?.promises ?? []).filter(p => row.promises?.includes(p.id)).map(p => `Promised by ${clock(p.deadline)}${p.overdue ? ', late' : ''}`);
    return [!row.answer && (row.relayed || !row.done) && 'No answer yet', row.owner && `Reply due from ${actorName(data, row.owner)}`, doing(row.work ?? []), ...promises].filter(Boolean).join(' · ');
  }
  const rows = $derived((data.recent?.said ?? []).map((row, at, all) => {
    const latest = !row.relayed && all.findIndex(one => !one.relayed && one.thread === row.thread) === at;
    const about = row.relayed ? `Not verified, relayed from ${row.relayed}` : row.about && line(row.about);
    return { ...row, text: line(row.text), about, now: now(row), asked: latest ? data.decisions?.find(d => d.thread === row.thread)?.question : undefined };
  }));
  const tasklessThreads = $derived.by(() => {
    const done = new Set<string>();
    for (const row of rows) {
      if (!row.done || row.relayed || row.asked) continue;
      const peers = rows.filter(one => one.thread === row.thread);
      if (peers.every(one => one.done && !one.relayed && !one.answer?.unseen && !one.asked)) done.add(row.thread);
    }
    return done;
  });
  const done = $derived(rows.filter(row => !row.asked && row.answer && !row.answer.unseen && row.now === 'Accepted'));
  const finished = $derived(rows.filter(row => tasklessThreads.has(row.thread) && !done.includes(row)));
  const normal = $derived(rows.filter(row => !done.includes(row) && !finished.includes(row)));
  const empty = $derived(!rows.length);
</script>

{#snippet card(row: (typeof rows)[number])}
  <a class="row" data-recent={row.thread} data-said={row.id} href={addressOf(data, root, boardKeyOf(data, row.thread) || 'other', row.thread)} onclick={e => inside(e, () => open(row.thread, row.asked ?? row.answer?.id))}>
    {#if row.about}<span class="about">{row.about}</span>{/if}
    <span class="said">{row.text}</span><time datetime={row.at} title={clock(row.at)}>{stamp(row.at)}</time>
    {#if row.answer}<span class="answer">{#if row.answer.unseen}<i role="img" aria-label="New answer">{'● '}</i>{/if}{line(row.answer.text)}</span>{/if}
    {#if row.asked || row.now}<span class="now" class:yours={row.asked}>{[row.asked && 'Waiting for you', row.now].filter(Boolean).join(' · ')}</span>{/if}
  </a>
{/snippet}

<section aria-label="Recent conversations">
  <h2>Recent</h2>
  {#each normal as row (row.id)}
    {@render card(row)}
  {/each}
  {#if done.length}<details class="done"><summary>{done.length} accepted</summary>{#each done as row (row.id)}{@render card(row)}{/each}</details>{/if}
  {#if finished.length}<details class="done"><summary>{new Set(finished.map(row => row.thread)).size} done</summary>{#each finished as row (row.id)}{@render card(row)}{/each}</details>{/if}
  {#if data.recent}<p class="muted">{empty ? 'No messages from you yet.' : 'Up to 50 of your newest messages are shown, and up to 50 relayed ones. Search above for older ones.'}</p>
  {:else if failed}<Notice id="recent-unavailable" class="muted">Your messages could not be loaded. Trying again…</Notice>
  {:else}<p class="muted">Loading your messages…</p>{/if}
</section>

<style>
  h2 { margin: var(--g3) 0 0; padding: var(--g2) var(--g4); background: var(--row); font-size: var(--fs-ui); letter-spacing: .05em; text-transform: uppercase; color: var(--dim); }
  .row { display: grid; grid-template-columns: minmax(0, 1fr) max-content; gap: var(--g1) var(--g3); align-items: baseline; min-height: var(--tap); margin: 0; padding: var(--g3) var(--g4); border-bottom: 1px solid var(--line); color: var(--fg); text-decoration: none; content-visibility: auto; contain-intrinsic-height: auto calc(var(--tap) * 2.5); }
  .said, .answer { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; font-family: var(--sans); font-size: var(--fs-body); line-height: 1.45; }
  .said { font-weight: 700; }
  .about, .answer, .now { grid-column: 1 / -1; }
  .answer { color: var(--fg-muted); }
  .about { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .about, .now, time, summary, .muted { color: var(--dim); font-size: var(--fs-ui); }
  i { color: var(--work); font-style: normal; }
  .yours { color: var(--need); font-weight: 700; }
  summary { cursor: pointer; }
  .done > summary { display: flex; align-items: center; min-height: var(--tap); padding: 0 var(--g4); }
  .muted { margin: 0; padding: var(--g3) var(--g4); }
</style>
