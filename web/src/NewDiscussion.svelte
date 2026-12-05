<script lang="ts">
  import { onMount } from 'svelte';
  import type { Workspace, Submit, Target } from './workspace.ts';
  let { data, send, disabled }: { data: Workspace; send: Submit; disabled: boolean } = $props();
  let kind = $state<'document' | 'mission' | 'session' | 'main'>('document');
  let id = $state('');
  let reference = $state('');
  let version = $state('');
  let anchor = $state('');
  let body = $state('');
  let session = $state('');
  let loaded = $state(false);
  const storageKey = 'ac.workspace.discussion.draft';
  onMount(() => {
    try {
      const draft = JSON.parse(localStorage.getItem(storageKey) ?? '{}');
      if (['document', 'mission', 'session', 'main'].includes(draft.kind)) kind = draft.kind;
      id = draft.id ?? ''; reference = draft.reference ?? ''; version = draft.version ?? '';
      anchor = draft.anchor ?? ''; body = draft.body ?? ''; session = draft.session ?? '';
    } catch { /* @recovery An unreadable local draft cannot replace preserved source messages. */ }
    loaded = true;
  });
  $effect(() => { if (loaded) localStorage.setItem(storageKey, JSON.stringify({ kind, id, reference, version, anchor, body, session })); });
  async function submit() {
    const target: Target = kind === 'main' ? { kind } : kind === 'document' ? { kind, id, reference, version, anchor: anchor || null } : { kind, id };
    if (await send({ operation: 'discuss', target, body, session: session || null })) body = '';
  }
</script>
<details class="panel"><summary>Start a conversation</summary>
  <form onsubmit={event => { event.preventDefault(); void submit(); }}>
    <label>Conversation about<select bind:value={kind} onchange={() => id = ''}><option value="document">Document</option><option value="mission">Mission</option><option value="session">Session</option><option value="main">Main role</option></select></label>
    {#if kind === 'document'}<label>Stable document identifier<input bind:value={id} required pattern="[A-Za-z0-9._-]+" /></label><label>Document reference<input bind:value={reference} required /></label><label>Observed version<input bind:value={version} required /></label><label>Quoted anchor<textarea bind:value={anchor} rows="2"></textarea></label>
    {:else if kind === 'mission'}<label>Mission<select bind:value={id} required><option value="" disabled>Select a mission</option>{#each data.journal.missions as mission}<option value={mission.id}>{mission.revisions.at(-1)!.title}</option>{/each}</select></label>
    {:else if kind === 'session'}<label>Session<select bind:value={id} required><option value="" disabled>Select a session</option>{#each data.sessions as member}<option value={member.id}>{member.label}</option>{/each}</select></label>{/if}
    <label>Original message<textarea bind:value={body} rows="4" required maxlength="65536"></textarea></label>
    <label>Route to<select bind:value={session}><option value="">Unassigned</option>{#each data.sessions as member}<option value={member.id}>{member.label}</option>{/each}</select></label>
    <button disabled={disabled}>Open conversation</button>
  </form>
</details>
<style>details { margin: 20px 0; } summary { cursor: pointer; font-weight: 600; } form { margin-top: 20px; }</style>
