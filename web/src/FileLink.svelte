<script lang="ts">
  import { onMount } from 'svelte';
  import { FilesClient, type FileEntry, type FileRef } from './files.ts';
  let { reference, files, open }: { reference: string; files: FilesClient; open: (reference: FileRef) => void } = $props();
  let entry = $state<FileEntry | null>(null);
  let explanation = $state('Checking file exposure…');
  onMount(async () => {
    if (!reference.startsWith('/')) return;
    try { entry = await files.read<FileEntry>('resolve', { reference }); }
    catch (cause) { explanation = cause instanceof Error ? cause.message : 'This reference is unavailable.'; }
  });
</script>
{#if reference.startsWith('/')}
  {#if entry}<button class="file-link" onclick={() => open(entry!.reference)}>Open file</button>
  {:else}<span class="file-unavailable">{explanation}</span>{/if}
{/if}
<style>
  .file-link { font-size: 11px; padding: 5px 9px; margin: 7px 0; display: block; }
  .file-unavailable { font-size: 10px; display: block; color: #867b61; }
</style>
