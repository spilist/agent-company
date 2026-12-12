<script lang="ts">
  import { subjects } from './wikiLinks.ts';
  import type { Question, Workspace } from './workspace.ts';
  let { root, data, question }: { root: string; data: Workspace; question: Question } = $props();
  const links = $derived(subjects(data, root, question));
</script>
{#each links as link}
  <a data-sveltekit-reload href={link.href}>{question.about?.kind === 'thread' ? 'Conversation' : 'Wiki'} · {link.title} ↗</a>
{:else}
  {#if question.about}<span class="muted">Decision subject unavailable</span>{/if}
{/each}
<style>
  a { display: block; min-height: var(--tap); padding-block: var(--g3); font-size: var(--fs-read); line-height: 1.6; overflow-wrap: anywhere; }
</style>
