<script lang="ts">
  import type { Repository, Session, ReleaseTarget } from './workspace.ts';

  let { repository, sessions, send, disabled }: {
    repository: Repository; sessions: Session[]; disabled: boolean;
    send: (command: Record<string, unknown>) => Promise<boolean>;
  } = $props();
  let edit = $state<{
    destination: string; host: string; executor: string; expected: string | null;
    settings: { name: string; ready: boolean }[];
  } | null>(null);

  function configure(destination = '', target?: ReleaseTarget) {
    edit = {
      destination, host: target?.host ?? '', executor: target?.executor ?? '', expected: target?.key ?? null,
      settings: Object.entries(target?.settings ?? {}).map(([name, ready]) => ({ name, ready }))
    };
  }

  async function save() {
    if (!edit) return;
    const settings = Object.fromEntries(edit.settings.map(s => [s.name, s.ready]));
    if (await send({ operation: 'release_target', slug: repository.slug, ...edit, settings })) edit = null;
  }
</script>

<details>
  <summary>Release targets and settings</summary>
  <p>Requests wait for the assigned executor to verify the commit. Readiness is reported manually. Keep values on the execution host.</p>
  {#each Object.entries(repository.release_targets ?? {}) as [destination, target] (destination)}
    {#key target.key}
      <section>
        <strong>{destination}</strong> · {target.host} / {target.executor}
        <p>{target.status} · {target.updated_at}</p>
        {#if target.revision}<p>Requested <code>{target.revision}</code></p>{/if}
        {#if target.observed}<p>Observed <code>{target.observed}</code></p>{/if}
        {#each Object.entries(target.settings) as [name, ready]}
          <p data-label><code>{name}</code> · {ready ? 'ready' : 'missing'}</p>
        {/each}
        {#if target.status === 'uncertain'}
          <p>Awaiting target readback by {target.executor}. Do not repeat the deployment.</p>
        {:else if target.status === 'requested'}
          <button type="button" {disabled} onclick={() => void send({
            operation: 'release_target', slug: repository.slug, destination, host: target.host,
            executor: target.executor, settings: target.settings, expected: target.key
          })}>Withdraw request to {destination}</button>
        {:else}
          <button type="button" disabled={disabled || !!edit} onclick={() => configure(destination, target)}>Edit target</button>
          <form onsubmit={e => {
            e.preventDefault();
            void send({ operation: 'release', slug: repository.slug, destination, expected: target.key, revision: new FormData(e.currentTarget).get('revision') });
          }}>
            <label>Verified commit<input name="revision" required pattern={'([a-f0-9]{40}|[a-f0-9]{64})'} maxlength="64" /></label>
            <button disabled={disabled || !!edit || Object.values(target.settings).includes(false)}>Request release to {destination}</button>
          </form>
        {/if}
      </section>
    {/key}
  {/each}
  {#if edit}
    {@const duplicate = new Set(edit.settings.map(s => s.name)).size !== edit.settings.length}
    <form onsubmit={e => { e.preventDefault(); void save(); }}>
      <label>Destination<input required readonly={!!edit.expected} pattern="[A-Za-z0-9][A-Za-z0-9_.\-]*" maxlength="63" bind:value={edit.destination} /></label>
      <label>Execution host<input required pattern="[A-Za-z0-9][A-Za-z0-9_.\-]*" maxlength="63" bind:value={edit.host} /></label>
      <label>Executor session<select required bind:value={edit.executor}>
        <option value="">Choose a session</option>
        {#each sessions as session}<option value={session.id}>{session.id} · {session.label}</option>{/each}
      </select></label>
      {#each edit.settings as setting, i}
        <div>
          <label>Setting name<input required maxlength="128" pattern="[A-Za-z_][A-Za-z0-9_]*" bind:value={setting.name} autocomplete="off" /></label>
          <label><input type="checkbox" bind:checked={setting.ready} /> Ready</label>
          <button type="button" onclick={() => edit?.settings.splice(i, 1)}>Remove</button>
        </div>
      {/each}
      <button type="button" disabled={edit.settings.length >= 128} onclick={() => edit?.settings.push({name: '', ready: false})}>Add setting</button>
      {#if duplicate}<p>Use each name once.</p>{/if}
      <button disabled={disabled || duplicate}>Save target</button>
      <button type="button" onclick={() => edit = null}>Cancel</button>
    </form>
  {:else}
    <button type="button" {disabled} onclick={() => configure()}>Add target</button>
  {/if}
</details>

<style>
  details { margin-block: var(--g5); overflow-wrap: anywhere; }
  summary, button, input, select { min-height: var(--tap); min-width: var(--tap); }
  summary { cursor: pointer; font-weight: 600; }
  p { margin: var(--g3) 0; }
  section { border-block-start: 1px solid currentColor; padding-block: var(--g5); }
  form, div { display: flex; gap: var(--g4); align-items: end; flex-wrap: wrap; margin-block-start: var(--g4); }
  div { width: 100%; }
  label { display: grid; gap: var(--g1); max-width: 100%; }
  input, select { max-width: 100%; color: inherit; background: transparent; padding: var(--g2); border: 1px solid currentColor; border-radius: .35rem; }
</style>
