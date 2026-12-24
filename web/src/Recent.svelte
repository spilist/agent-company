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
    return [!row.answer && 'No answer yet', row.owner && `Reply due from ${actorName(data, row.owner)}`, doing(row.work ?? []), ...promises].filter(Boolean).join(' · ');
  }
  const rows = $derived((data.recent?.said ?? []).map((row, at, all) => {
    const latest = !row.relayed && all.findIndex(one => !one.relayed && one.thread === row.thread) === at;
    const about = row.relayed ? `Not verified, relayed from ${row.relayed}` : row.about && line(row.about);
    return { ...row, text: line(row.text), about, now: now(row), asked: latest ? data.decisions?.find(d => d.thread === row.thread)?.question : undefined };
  }));
  const done = $derived(rows.filter(row => row.now === 'Accepted' && row.answer && !row.answer.unseen && !row.asked));
  const terminal = $derived(data.recent?.terminal);
  const shown = $derived.by(() => {
    const left = [...terminal?.words ?? []];
    const take = (since: string) => { const at = left.findIndex(w => Date.parse(w.at) <= Date.parse(since)); return left.splice(0, at < 0 ? left.length : at); };
    return [...rows.filter(row => !done.includes(row)).map(row => ({ words: take(row.at), row })), { words: left, row: undefined }];
  });
  const empty = $derived(!rows.length && !terminal?.words.length && terminal?.complete !== false);
</script>

{#snippet card(row: (typeof rows)[number])}
  <a class="row" data-recent={row.thread} data-said={row.id} href={addressOf(data, root, boardKeyOf(data, row.thread) || 'other', row.thread)} onclick={e => inside(e, () => open(row.thread, row.asked ?? row.answer?.id))}>
    {#if row.about}<span class="about">{row.about}</span>{/if}
    <span class="said">{row.text}</span><time datetime={row.at} title={clock(row.at)}>{stamp(row.at)}</time>
    {#if row.answer}<span class="answer">{#if row.answer.unseen}<i role="img" aria-label="New answer">{'● '}</i>{/if}{line(row.answer.text)}</span>{/if}
    {#if row.asked || row.now}<span class="now" class:yours={row.asked}>{[row.asked && 'Waiting for you', row.now].filter(Boolean).join(' · ')}</span>{/if}
  </a>
{/snippet}
{#snippet spoken(word: NonNullable<typeof terminal>['words'][number])}
  <span class="said">{line(word.text)}</span><time datetime={word.at} title={clock(word.at)}>{stamp(word.at)}</time>
{/snippet}

<section aria-label="Recent conversations">
  <h2>Recent</h2>
  {#each shown as { words, row } (row?.id ?? '')}
    {#if words.length > 1}
      <details class="terminal" data-recent-terminal={words.length}><summary class="row"><span class="about">In the terminal, {words.length} messages</span>{@render spoken(words[0]!)}</summary>
        {#each words.slice(1) as word (word.id)}<p class="row">{@render spoken(word)}</p>{/each}</details>
    {:else if words[0]}<p class="row terminal" data-recent-terminal="1"><span class="about">In the terminal</span>{@render spoken(words[0])}</p>{/if}
    {#if row}{@render card(row)}{/if}
  {/each}
  {#if done.length}<details class="done"><summary>{done.length} accepted</summary>{#each done as row (row.id)}{@render card(row)}{/each}</details>{/if}
  {#if data.recent}<p class="muted">{empty ? 'No messages from you yet.' : 'Up to 50 of your newest messages are shown, and up to 50 relayed ones. Search above for older ones.'}
    {terminal?.words.length ? `Terminal words shown up to ${clock(terminal.words[0]!.at)}, the newest ${terminal.words.length}. Their answers are in the terminal.` : ''} {terminal?.complete === false ? 'Some terminal messages may be missing.' : ''}</p>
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
  details.terminal > summary::before { content: none; }
  .terminal > summary .about::after { content: ' ▸'; }
  .terminal[open] > summary .about::after { content: ' ▾'; }
  .terminal .said { color: var(--fg-muted); font-weight: 400; }
  .done > summary { display: flex; align-items: center; min-height: var(--tap); padding: 0 var(--g4); }
  .muted { margin: 0; padding: var(--g3) var(--g4); }
</style>
