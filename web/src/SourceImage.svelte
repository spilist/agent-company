<script lang="ts">
  let { source }: { source: unknown } = $props();
  let url = $state('');
  $effect(() => {
    url = '';
    if (!source || typeof source !== 'object') return;
    const value = source as { type?: unknown; media_type?: unknown; data?: unknown };
    if (value.type !== 'base64' || typeof value.data !== 'string' || value.data.length > 4 * 1024 * 1024 || typeof value.media_type !== 'string') return;
    try {
      const raw = atob(value.data);
      const bytes = Uint8Array.from(raw, c => c.charCodeAt(0));
      const starts = (signature: number[]) => signature.every((byte, i) => bytes[i] === byte);
      const valid = value.media_type === 'image/png' && starts([137, 80, 78, 71, 13, 10, 26, 10])
        || value.media_type === 'image/jpeg' && starts([255, 216, 255])
        || value.media_type === 'image/gif' && (starts([71, 73, 70, 56, 55, 97]) || starts([71, 73, 70, 56, 57, 97]))
        || value.media_type === 'image/webp' && starts([82, 73, 70, 70]) && bytes.length >= 12 && bytes[8] === 87 && bytes[9] === 69 && bytes[10] === 66 && bytes[11] === 80;
      if (!valid) return;
      const objectUrl = URL.createObjectURL(new Blob([bytes], { type: value.media_type }));
      url = objectUrl;
      return () => URL.revokeObjectURL(objectUrl);
    } catch { /* The preserved source remains available, but it is not a supported image. */ }
  });
</script>
{#if url}<a href={url} target="_blank" rel="noreferrer" aria-label="Open attached image"><img src={url} alt="Attached to captured input" loading="lazy" /></a>{:else}<p>Attached image cannot be inspected here.</p>{/if}
<style>a { display: inline-flex; align-items: center; justify-content: center; min-width: 44px; min-height: 44px; max-width: 100%; margin: 10px 0; } img { display: block; max-width: 100%; max-height: 400px; object-fit: contain; }</style>
