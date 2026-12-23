<script lang="ts">
  import { getContext } from 'svelte';
  import { covers } from './boardScope.ts';
  import Notice from './Notice.svelte';
  import { wantThreads } from './wants.svelte.ts';
  import type { Workspace } from './workspace.ts';
  let { data, thread, tag = 'p' }: { data: Workspace; thread?: string; tag?: string } = $props();
  wantThreads(() => thread && !covers(data, thread) ? [thread] : []);
  const connected = getContext<(() => boolean) | undefined>('connected');
</script>
{#if !covers(data, thread)}<Notice id="conversation-rest" {tag} class="muted">{connected?.() ?? true ? 'Loading the rest of this conversation…' : 'Not all of this conversation is here. The rest could not be loaded.'}</Notice>{/if}
