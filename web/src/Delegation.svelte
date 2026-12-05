<script lang="ts">
  import { targetKey, threadTitle, type Workspace, type Submit, type Capability } from './workspace.ts';
  let { data, send, disabled }: { data: Workspace; send: Submit; disabled: boolean } = $props();
  let session = $state('');
  let scope = $state('');
  let source = $state('');
  let capabilities = $state<Capability[]>([]);
  let reason = $state('');
  let revoke = $state('');
  let revocationReason = $state('');
  const choices: { value: Capability; label: string }[] = [{ value: 'create', label: 'Start work and conversations' }, { value: 'work', label: 'Execute work' }, { value: 'manage', label: 'Manage requirements and assignments' }, { value: 'assess', label: 'Assess as named consumer' }, { value: 'publish', label: 'Adopt knowledge' }];
  const sources = $derived([
    ...data.comments.filter(c => c.actor === 'commander').map(c => ({ label: c.body.slice(0, 100), source: c.source })),
    ...data.journal.missions.map(m => ({ label: m.revisions[0].title, source: m.revisions[0].source })),
  ].filter((item, index, all) => all.findIndex(other => JSON.stringify(other.source) === JSON.stringify(item.source)) === index));
</script>
<details class="panel delegation">
  <summary>Delegated authority · {data.grants.filter(g => !g.revoked_at).length} active grants</summary>
  {#each data.grants as grant}
    <article><strong>{data.sessions.find(s => s.id === grant.session)?.label ?? grant.session}</strong> · {grant.revoked_at ? 'Revoked' : 'Active'}<p>{grant.capabilities.join(', ')} · {grant.scope.kind === 'company' ? 'Company scope' : grant.scope.key}</p><p>{grant.reason}</p><details><summary>Original authority source</summary><code>{grant.source.session} / {grant.source.event}</code><p><code>{grant.source.snapshot}</code></p></details>{#if grant.revoked_at}<p>{grant.revocation_reason}</p>{:else if data.actor === 'commander'}<button onclick={() => { revoke = grant.id; revocationReason = ''; }}>Revoke grant</button>{/if}</article>
  {/each}
  {#if data.actor === 'commander'}
    {#if revoke}<form onsubmit={event => { event.preventDefault(); void send({ operation: 'revoke', grant: revoke, reason: revocationReason }).then(ok => { if (ok) revoke = ''; }); }}><label>Reason for revocation<input bind:value={revocationReason} required /></label><button disabled={disabled}>Confirm revocation</button><button type="button" onclick={() => revoke = ''}>Cancel</button></form>{/if}
    <form onsubmit={event => { event.preventDefault(); void send({ operation: 'grant', session, scope: scope ? { kind: 'target', key: scope } : { kind: 'company' }, capabilities, source: JSON.parse(source), reason }).then(ok => { if (ok) reason = ''; }); }}>
      <h3>Issue a delegation</h3>
      <label>Session<select bind:value={session} required><option value="" disabled>Select a registered session</option>{#each data.sessions as member}<option value={member.id}>{member.label}</option>{/each}</select></label>
      <label>Scope<select bind:value={scope}><option value="">Company</option>{#each data.threads as thread}<option value={targetKey(thread.target)}>{threadTitle(data, thread)}</option>{/each}</select></label>
      <fieldset><legend>Permitted decisions</legend>{#each choices as choice}<label class="choice"><input type="checkbox" bind:group={capabilities} value={choice.value} />{choice.label}</label>{/each}</fieldset>
      <label>Preserved original instruction<select bind:value={source} required><option value="" disabled>Select the authorizing message</option>{#each sources as choice}<option value={JSON.stringify(choice.source)}>{choice.label}</option>{/each}</select></label>
      <label>How does that instruction authorize this scope?<textarea bind:value={reason} rows="3" required></textarea></label>
      <p class="muted">A grant records the original instruction's scope. Assignment and registration alone do not authorize decisions.</p>
      <button disabled={disabled || !source || !capabilities.length}>Issue grant</button>
    </form>
  {/if}
</details>
<style>
  .delegation { margin: 20px 0; }
  summary { cursor: pointer; font-weight: 600; }
  article { border-top: 1px solid #dce2d8; margin: 20px 0; padding-top: 14px; font-size: .85rem; }
  article button { margin-top: 12px; }
  code { overflow-wrap: anywhere; }
  form { border-top: 1px solid #dce2d8; padding-top: 16px; margin-top: 20px; }
  fieldset { border: 1px solid #cbd2ca; border-radius: 6px; }
  .choice { display: flex; align-items: center; margin: 10px 0; font-weight: 400; }
  .choice input { width: auto; }
</style>
