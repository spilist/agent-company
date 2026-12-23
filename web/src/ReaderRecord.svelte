<script lang="ts">
  import { productOfThread } from './products.ts';
  import { conversation } from './wikiLinks.ts';
  import { actorName, askedOf, isLandingRecord, type Workspace } from './workspace.ts';
  import LandingRecord from './LandingRecord.svelte';
  import Message from './Message.svelte';
  import { oneLine } from './messageText.ts';
  import { readDecision, type readerLinks } from './readerLinks.ts';
  import Notice from './Notice.svelte';
  import Rest from './Rest.svelte';
  import { covers } from './boardScope.ts';
  let { data, root, url, links, loadImage }: { loadImage: (id: string) => Promise<string>; links: ReturnType<typeof readerLinks>; data: Workspace; root: string; url: URL } = $props();
  const id = $derived(url.searchParams.get('id'));
  const question = $derived(data.questions.find(q => q.id === id));
  const decision = $derived(url.searchParams.get('read') === 'decision');
  const thread = $derived((decision ? question?.thread : id) ?? undefined);
  const repo = $derived(thread && productOfThread(data, thread));
  const source = $derived(thread && conversation(data, root, thread, decision ? question?.id : undefined));
  const messages = $derived(data.comments.filter(c => c.thread === thread));
  const answer = $derived(data.comments.find(c => c.id === question?.answer));
</script>
{#if source}
  {#if decision && question}
    <section data-decision-target={question.id}>
      <p class="muted">Decision · {question.state}</p>
      <div class="asked" role="heading" aria-level="1"><Message text={askedOf(question, messages.find(m => m.id === question.id))} {links} {repo} /></div>
      {#if question.grounds}<div class="prose"><Message text={question.grounds} {links} {repo} /></div>{/if}
      {#each links.decisionLinks(question) as subject}
        {#if subject.href}<p><a data-sveltekit-reload data-reader={subject.href.startsWith(root + '?') ? true : undefined} href={subject.href}>{subject.title}</a></p>{/if}
      {/each}
      {#if answer}<strong>{actorName(data, answer.actor)}</strong><div class="prose"><Message text={answer.body} {links} {repo} /></div>{/if}
      <Rest {data} {thread} />
    </section>
  {:else}
    <h1>{source.title === oneLine(messages.find(m => !isLandingRecord(m))?.body ?? '', 95) ? 'Conversation' : source.title}</h1>
    <Rest {data} {thread} />
    {#each messages as message (message.id)}
      {#if isLandingRecord(message)}<LandingRecord {data} record={message} load={loadImage} />{:else}
      <section data-entry={message.id}>
        <strong>{actorName(data, message.actor)}</strong>
        <time class="muted" datetime={message.recorded_at}>{new Date(message.recorded_at).toLocaleString('en')}</time>
        <div class="prose"><Message text={message.body} {links} {repo} names /></div>
        {#if data.questions.some(q => q.id === message.id)}
          <a data-reader href={readDecision(root, message.id)}>Read decision</a>
        {/if}
      </section>
      {/if}
    {:else}{#if covers(data, thread)}<p>No messages.</p>{/if}{/each}
  {/if}
  <a data-sveltekit-reload href={source.href}>Open in conversation ↗</a>
{:else if decision && !question ? data.scope : !covers(data, thread)}<Rest {data} {thread} />{:else}
  <Notice id="reader-not-found">Record not found.</Notice>
{/if}
<style>
  h1, .asked { font-size: var(--fs-title); }.asked { font-weight: 700; margin-block: var(--g5); }
  section { border-bottom: 1px solid var(--line); padding: var(--g5) 0; margin-bottom: var(--g5); }
  time { font-size: var(--fs-meta); margin-left: var(--g3); }
  .prose { font: var(--fs-read)/1.7 var(--sans); }
</style>
