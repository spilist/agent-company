<script lang="ts">
  import { mentions } from './wikiLinks.ts';
  import type { readerLinks } from './readerLinks.ts';
  import type { Listing } from './workspace.ts';
  // Without a reader catalogue (a prerendered page) the text keeps its wiki title links only.
  // `repo` is the repository the conversation's work runs in (productOfThread); its paths open in that checkout.
  let { text, links, data, root, repo }: { text: string; links?: ReturnType<typeof readerLinks>; data: Listing; root: string; repo?: string | null } = $props();
  const parts = $derived(links ? links.prose(text, repo) : mentions(data, root, text).map(({ title, href }) => ({ title, link: href ? { href, title } : undefined })));
</script>
{#each parts as part}{#if part.link}<a data-sveltekit-reload data-reader href={part.link.href} title={part.link.title}>{part.title}</a>{:else}{part.title}{/if}{/each}
