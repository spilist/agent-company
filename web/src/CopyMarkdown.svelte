<script lang="ts">
  import Notice from './Notice.svelte';
  let { source }: { source: string } = $props();
  let copied = $state(false), manual = $state(false), busy = $state(false);
  let copiedRevision = $state(0);

  async function copy() {
    busy = true;
    copied = manual = false;
    try {
      await navigator.clipboard.writeText(source);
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
{#if manual}
  <Notice id="copy-markdown-failed">Copy failed. Copy the selected Markdown manually.</Notice>
  <textarea aria-label="Markdown source" readonly value={source} {@attach select}></textarea>
{/if}

<style>
  button { min-height: var(--tap); }
  textarea { width: 100%; }
</style>
