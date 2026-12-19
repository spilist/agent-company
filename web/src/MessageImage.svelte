<script lang="ts">
  import type { ImageRef } from './workspace.ts';
  import Notice from './Notice.svelte';
  let { image, load }: { image: ImageRef; load: (id: string) => Promise<string> } = $props();
  let requested = $state('');
  // The browser cannot defer the authenticated fetch behind a blob URL.
  function whenVisible(node: HTMLElement) {
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) requested = image.id;
    });
    observer.observe(node);
    return { destroy: () => observer.disconnect() };
  }
</script>
{#if requested !== image.id}
  <button type="button" use:whenVisible onclick={() => requested = image.id}>Load attached image</button>
{:else}
{#await load(image.id)}<p class="muted">Loading attached image…</p>{:then url}<a href={url} target="_blank" rel="noreferrer"><img src={url} alt="Attached to this message" loading="lazy" /></a>{:catch}<Notice id="image-unavailable">The attached image is unavailable. Its preserved reference remains in this message.</Notice>{/await}
{/if}
<style>
  @media (max-width: 650px), (pointer: coarse) { button { min-height: var(--tap); } }
  img { display: block; max-width: 100%; max-height: 400px; object-fit: contain; margin: var(--g4) 0; }
</style>
