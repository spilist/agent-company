<script lang="ts">
  import Notice from './Notice.svelte';
  import Rest from './Rest.svelte';
  import Message from './Message.svelte';
  import { oneLine } from './messageText.ts';
  import { covers } from './boardScope.ts';
  import { conversation } from './wikiLinks.ts';
  import { actorName, askedOf, placeOf, repositoryOf, type Question, type Workspace } from './workspace.ts';

  let { data, root, repository, navigate }: {
    data: Workspace; root: string; repository: string;
    navigate: (event: MouseEvent, href: string, question: Question) => void;
  } = $props();
  let filter = $state('All'), opened = $state<Record<string, boolean>>({});
  const rows = $derived.by(() => {
    const messages = new Map(data.comments.map(c => [c.id, c]));
    const questions = new Map(data.questions.map(q => [q.id, q]));
    return data.questions.flatMap(q => {
      if (q.state !== 'answered' && q.state !== 'withdrawn' && q.state !== 'superseded') return [];
      const thread = data.threads.find(t => t.id === q.thread);
      if (repository && (!thread || repositoryOf(data, placeOf(data, thread)) !== repository)) return [];
      const answer = q.answer ? messages.get(q.answer) : undefined;
      const next = q.superseded_by ? questions.get(q.superseded_by) : undefined;
      const by = q.state === 'answered' ? q.respondent : '';
      const at = q.state === 'answered' ? q.recognition?.recorded_at ?? answer?.recorded_at
        : q.state === 'withdrawn' ? q.withdrawal?.recorded_at : next?.recorded_at;
      const main = by && !q.recognition && answer?.actor === by && answer.main_at_write === true;
      const group = by === 'commander' ? 'Commander' : main ? 'Main' : '';
      return [{ q, by, group, at, answer, next, asked: askedOf(q, messages.get(q.id)), replacement: next && askedOf(next, messages.get(next.id)), covered: covers(data, q.thread), source: conversation(data, root, q.thread, q.id) }];
    }).sort((a, b) => (b.at ?? '').localeCompare(a.at ?? ''));
  });
  const hasMain = $derived(rows.some(row => row.group === 'Main'));
  const selected = $derived(filter === 'Main' && !hasMain ? 'All' : filter);
</script>

<section aria-label="Decision history" class="board-card">
  <label>Decided by
    <select value={selected} onchange={event => filter = event.currentTarget.value}>
      <option>All</option><option>Commander</option>{#if hasMain}<option>Main</option>{/if}
    </select>
  </label>
  {#if selected === 'Main'}<p class="muted">Only answers recorded as main when written. Older records may lack this detail.</p>{/if}
  {#each rows.filter(row => selected === 'All' || row.group === selected) as { q, by, group, at, answer, next, asked, replacement, covered, source } (q.id)}
    <details ontoggle={event => { opened[q.id] = event.currentTarget.open; }}>
      <summary>
        <span class="muted">{#if by}Answered by {by === 'commander' ? 'Commander' : actorName(data, by)}{:else if q.withdrawal}Withdrawn by {actorName(data, q.withdrawal.actor)}{:else}Replaced by {next ? actorName(data, next.actor) : 'unknown'}{/if}
          · {#if at}<time datetime={at}>{new Date(at).toLocaleString()}</time>{:else if !covered}Time not loaded{:else}<Notice id="decision-history-unavailable" tag="span">Time unavailable</Notice>{/if}</span>
        {#if opened[q.id]}<div class="excerpt"><Message text={asked} /></div>{:else}<span class="excerpt">{oneLine(asked, 400)}</span>{/if}
      </summary>
      {#if by}
        {#if q.recognition}
          <p class="prose"><strong>{q.recognition.choice}</strong> · recorded by {actorName(data, q.recognition.actor)}</p>
          {#if q.recognition.rationale}<div class="prose"><Message text={q.recognition.rationale} /></div>{/if}
        {/if}
        {#if answer}<div class="prose"><Message text={answer.body} /></div>{:else if covered}<Notice id="decision-history-unavailable" class="prose">Answer unavailable</Notice>{/if}
      {:else if q.withdrawal}<div class="prose"><Message text={q.withdrawal.reason} /></div>
      {:else if next}<p class="muted">Replacement question</p><div class="prose"><Message text={replacement ?? ''} /></div>{#if opened[q.id] && next.thread !== q.thread}<Rest {data} thread={next.thread} />{/if}{/if}
      {#if q.grounds}<p class="muted">Grounds</p><div class="prose"><Message text={q.grounds} /></div>{/if}
      {#if opened[q.id]}<Rest {data} thread={q.thread} />{/if}
      {#if source}<a href={source.href} onclick={event => navigate(event, source.href, q)}>Open in conversation ↗</a>{:else}<Notice id="decision-history-unavailable">Conversation unavailable</Notice>{/if}
    </details>
  {:else}
    <p>No past decisions in this view.</p>
  {/each}
</section>

<style>
  section { overflow-wrap: anywhere; }
  label, a { display: flex; align-items: center; gap: var(--g3); }
  select { width: auto; }
  a, select, summary { min-height: var(--tap); }
  summary { padding-block: var(--g3); border-top: 1px solid var(--line); cursor: pointer; }
  .excerpt { display: block; font-size: var(--fs-read); }
  details:not([open]) .excerpt { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
</style>
