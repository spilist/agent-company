<script lang="ts">
  import type { ImageRef } from './workspace.ts';
  let { image, load }: { image: ImageRef; load: (id: string) => Promise<string> } = $props();
</script>
{#await load(image.id)}<p class="muted">Loading attached image…</p>{:then url}<a href={url} target="_blank" rel="noreferrer"><img src={url} alt="Attached to this message" loading="lazy" /></a>{:catch}<p role="alert">The attached image is unavailable. Its preserved reference remains in this message.</p>{/await}
<style>img { display: block; max-width: 100%; max-height: 400px; object-fit: contain; border-radius: 6px; margin: 10px 0; }</style>
