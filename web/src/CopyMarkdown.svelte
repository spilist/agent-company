<script lang="ts">
  import Notice from './Notice.svelte';
  // A loader reads the source on demand, so a failed prefetch still leaves a working button.
  let { source }: { source: string | ((signal: AbortSignal) => Promise<string>) } = $props();
  // Leaving the document cancels a read in flight, so a late answer never replaces a newer clipboard value.
  const leaving = new AbortController();
  $effect(() => () => leaving.abort());
  let copied = $state(false), manual = $state(false), busy = $state(false), unavailable = $state(false);
  let copiedRevision = $state(0);
  let text = $state('');

  async function copy() {
    busy = true;
    copied = manual = unavailable = false;
    try {
      text = typeof source === 'string' ? source : await source(leaving.signal);
    } catch {
      if (!leaving.signal.aborted) unavailable = true;
      busy = false;
      return;
    }
    if (leaving.signal.aborted) return;
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      copiedRevision++;
    } catch {
      manual = true;
    } finally {
      busy = false;
    }
  }

  function select(field: HTMLTextAreaElement) {
    field.focus();
    field.select();
  }
</script>

<button disabled={busy} onclick={copy}>Copy Markdown</button>
{#if copied}<Notice id="copy-markdown-copied" tag="span" revision={copiedRevision} onclear={() => copied = false}>Copied</Notice>{/if}
{#if unavailable}<Notice id="copy-markdown-unavailable">The Markdown could not be read. Try Copy Markdown again.</Notice>{/if}
{#if manual}
  <Notice id="copy-markdown-failed">Copy failed. Copy the selected Markdown manually.</Notice>
  <textarea aria-label="Markdown source" readonly value={text} {@attach select}></textarea>
{/if}

<style>
  button { min-height: var(--tap); }
  textarea { width: 100%; }
</style>
