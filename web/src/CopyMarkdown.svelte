<script lang="ts">
  let { source }: { source: string } = $props();
  let copied = $state(false), manual = $state(false), busy = $state(false);

  async function copy() {
    busy = true;
    copied = manual = false;
    try {
      await navigator.clipboard.writeText(source);
      copied = true;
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
{#if copied}<span role="status">Copied</span>{/if}
{#if manual}
  <p role="status">Copy failed. Copy the selected Markdown manually.</p>
  <textarea aria-label="Markdown source" readonly value={source} {@attach select}></textarea>
{/if}

<style>
  button { min-height: var(--tap); }
  textarea { width: 100%; }
</style>
