<script lang="ts">
  import { productOfThread } from './products.ts';
  import { conversation } from './wikiLinks.ts';
  import { actorName, isCut, isLandingRecord, type Workspace } from './workspace.ts';
  import LandingRecord from './LandingRecord.svelte';
  import { readDecision, type readerLinks } from './readerLinks.ts';
  import Notice from './Notice.svelte';
  let { data, root, url, links, loadImage }: { loadImage: (id: string) => Promise<string>; links: ReturnType<typeof readerLinks>; data: Workspace; root: string; url: URL } = $props();
  const id = $derived(url.searchParams.get('id'));
  const question = $derived(data.questions.find(q => q.id === id));
  const decision = $derived(url.searchParams.get('read') === 'decision');
  const thread = $derived(decision ? question?.thread : id);
  const repo = $derived(thread && productOfThread(data, thread));
  const source = $derived(thread && conversation(data, root, thread, decision ? question?.id : undefined));
  const messages = $derived(data.comments.filter(c => c.thread === thread));
  const asked = $derived(question?.body.endsWith('…') ? messages.find(m => m.id === question.id && !m.preview)?.body ?? question.body : question?.body);
  const answer = $derived(data.comments.find(c => c.id === question?.answer));
</script>
{#if source}
  {#if decision && question}
    <section data-decision-target={question.id}>
      <p class="muted">Decision · {question.state}</p>
      <h1>{asked}</h1>{#if isCut(asked, question.body_preview)}<p class="muted">The question is shortened here.</p>{/if}
      {#if question.grounds}<p class="prose">{question.grounds}</p>{#if isCut(question.grounds, question.grounds_preview)}<p class="muted">The grounds are shortened here.</p>{/if}{/if}
      {#each links.decisionLinks(question) as subject}
        {#if subject.href}<p><a data-sveltekit-reload data-reader={subject.href.startsWith(root + '?') ? true : undefined} href={subject.href}>{subject.title}</a></p>{/if}
      {/each}
      {#if answer}<strong>{actorName(data, answer.actor)}</strong><p class="prose">{answer.body}</p>{#if isCut(answer.body, answer.preview)}<p class="muted">The answer is shortened here.</p>{/if}{/if}
    </section>
  {:else}
    <h1>{source.title === messages.find(m => !isLandingRecord(m))?.body.trim().replace(/\s+/g, ' ').slice(0, 95) ? 'Conversation' : source.title}</h1>
    {#each messages as message (message.id)}
      {#if isLandingRecord(message)}<LandingRecord {data} record={message} load={loadImage} />{:else}
      <section data-entry={message.id}>
        <strong>{actorName(data, message.actor)}</strong>
        <time class="muted" datetime={message.recorded_at}>{new Date(message.recorded_at).toLocaleString('en')}</time>
        <p class="prose">{#each links.parts(message.body, repo ? { repo, path: '' } : undefined) as part}{#if part.link}<a data-reader href={part.link.href}>{part.title}</a>{:else}{part.title}{/if}{/each}</p>
        {#if data.questions.some(q => q.id === message.id)}
          <a data-reader href={readDecision(root, message.id)}>Read decision</a>
        {/if}
      </section>
      {/if}
      {#if isCut(message.body, message.preview)}<p class="muted">This message is shortened here.</p>{/if}
    {:else}<p>No messages.</p>{/each}
  {/if}
  <a data-sveltekit-reload href={source.href}>Open in conversation ↗</a>
{:else}
  <Notice id="reader-not-found">Record not found.</Notice>
{/if}
<style>
  h1 { font-size: var(--fs-title); }
  section { border-bottom: 1px solid var(--line); padding: var(--g5) 0; margin-bottom: var(--g5); }
  time { font-size: var(--fs-meta); margin-left: var(--g3); }
  .prose { font: var(--fs-read)/1.7 var(--sans); }
</style>
