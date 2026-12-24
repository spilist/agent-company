<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte';
  import SettingsModal from '../../vendor/overlord/web/src/SettingsModal.svelte';
  import { loadLocalSettings, pushSettingsToHosts, saveLocalSettings, type AppSettings } from '../../vendor/overlord/web/src/settings';
  import PushSettings from './PushSettings.svelte';
  import SettingRow from './SettingRow.svelte';
  import ViewportReading from './ViewportReading.svelte';
  import Notice from './Notice.svelte';
  import { verdict } from './readiness.ts';
  import type { SettingEdits } from './settingEdits.svelte.ts';
  import { chooseTheme, storedTheme, themeKept, type Theme } from './theme';
  import { actorName, isFirst, type First, type Machine, type Workspace } from './workspace.ts';

  let { data, edits, settings = $bindable(), root, endpoint, token, wide, online, version, notice, whole, disconnect, onclose }: {
    data: First | Workspace; edits: SettingEdits; settings: AppSettings; root: string; endpoint: string; token: string; wide: boolean; online: boolean; version: string; notice: Snippet;
    whole: () => void; disconnect: () => void; onclose: () => void;
  } = $props();

  const commander = $derived(data.actor === 'commander'), locked = $derived(!commander || !online || edits.busy), seat = $derived(data.seat);
  const full = $derived(isFirst(data) || data.scope ? undefined : data);
  const main = $derived(full?.commissions.find(c => c.role === 'main' && !c.revoked_at));
  const goals = $derived(data.home?.stalled ? { limit: data.home.stalled.wip_limit, open: data.home.stalled.wip_open } : 'wip' in data ? { limit: data.wip.max_open_goals, open: data.wip.open_goals } : undefined);
  const kept = $derived(JSON.stringify(settings) === JSON.stringify(loadLocalSettings()));
  let theme = $state<Theme>(storedTheme());
  const machines = $derived(data.seat?.machines ?? []);
  const every = $derived<Machine>({ host: 'every machine', local: false, checked_at: null, fresh: false, agents: machines[0]?.agents ?? [] });
  const unnamed = (m: Machine) => m.local && m.checked_at === null;
  const loose = $derived((seat?.skip ?? []).filter(entry => { const host = entry.split('@')[1]; return !(host ? machines.some(m => m.host === host && !unnamed(m)) : every.agents.some(a => a.name === entry)); }));
  const status = (id: string, said = '') => ({ said, saving: edits.saving?.id === id, failed: edits.failed(id) });
  const step = (limit: number) => void edits.save('limit', limit, `goal limit ${limit}`, { operation: 'wip', limit });
  function saveSeat(id: string, value: boolean, what: string, next: { enabled?: boolean; skip?: string[]; models?: Record<string, string[]> }) {
    const { enabled, skip, version: expected } = seat!;
    const command = next.models
      ? { operation: 'seat_loop', enabled, skip, ...next, models: { ...seat!.models, ...next.models }, expected }
      : { operation: 'seat_loop', enabled, skip, ...next, expected };
    void edits.save(id, value, what, command);
  }
  let editing = $state('');
  let draft = $state<string[]>([]);
  function editModels(key: string, cli: string) {
    editing = editing === key ? '' : key;
    draft = [...(seat?.models?.[cli] ?? [])];
  }
  function saveModels(cli: string, key: string) {
    const list = draft.map(m => m.trim()).filter(Boolean);
    const id = `${key}-models`;
    const { enabled, skip, version: expected } = seat!;
    void edits.save(id, true, `${cli} models`, { operation: 'seat_loop', enabled, skip, models: { ...seat!.models, [cli]: list }, expected });
  }
  function moveModel(index: number, step: number) {
    const next = [...draft];
    const at = index + step;
    if (at < 0 || at >= next.length) return;
    [next[index], next[at]] = [next[at]!, next[index]!];
    draft = next;
  }
  const within = (entry: string) => seat!.skip.filter(e => e.startsWith(`${entry}@`));
  const put = (entry: string, listed: boolean) => ({ skip: listed ? [...seat!.skip.filter(e => !within(entry).includes(e)), entry] : seat!.skip.filter(e => e !== entry) });
  onDestroy(() => edits.close());
  function change(next: AppSettings) {
    saveLocalSettings(next);
    settings = next;
    if (data.overlord) void pushSettingsToHosts([data.overlord], next);
  }
</script>

{#snippet toggle(id: string, title: string, on: boolean, said: string, act: () => void, fixed = false, host = '')}
  {@const shown = edits.saving?.id === id ? !!edits.saving.value : on}
  <SettingRow {title} {...status(id, said)}><button type="button" role="switch" aria-label={title + host} aria-checked={shown} disabled={locked || fixed} onclick={act}>{shown ? 'On' : 'Off'}</button></SettingRow>
{/snippet}

{#snippet models(cli: string, label: string, current: string | null | undefined, note: string | null | undefined, key: string, disabled: boolean)}
  {@const id = `${key}-models`}
  <button type="button" class="model-button" aria-label={`Models for ${label}`} disabled={locked || disabled} onclick={() => editModels(key, cli)}>{current ?? note ?? 'CLI default'}</button>
  {#if editing === key}
    <div class="models-editor" role="group" aria-label={`Ordered models for ${label}`}>
      <p class="model-note">{note ?? (current ? 'Model in use' : 'Ordered models')}</p>
      {#each draft as value, index (index)}
        <div class="model-row">
          <input aria-label={`Model ${index + 1} for ${label}`} value={value} oninput={e => { draft[index] = e.currentTarget.value; draft = [...draft]; }} placeholder="CLI default" />
          <button type="button" aria-label={`Move ${index + 1} up for ${label}`} disabled={locked || index === 0} onclick={() => moveModel(index, -1)}>↑</button>
          <button type="button" aria-label={`Move ${index + 1} down for ${label}`} disabled={locked || index === draft.length - 1} onclick={() => moveModel(index, 1)}>↓</button>
          <button type="button" aria-label={`Remove model ${index + 1} for ${label}`} disabled={locked || disabled} onclick={() => { draft = draft.filter((_, i) => i !== index); }}>×</button>
        </div>
      {/each}
      <div class="model-actions">
        <button type="button" disabled={locked || disabled} onclick={() => { draft = [...draft, '']; }}>Add model</button>
        <button type="button" disabled={locked || disabled} onclick={() => saveModels(cli, key)}>Save models</button>
        <button type="button" disabled={locked} onclick={() => { editing = ''; }}>Done</button>
      </div>
      {#if edits.failed(id)}<Notice id="setting-not-saved" tag="small" class="failed">{edits.failed(id)}</Notice>{/if}
    </div>
  {/if}
{/snippet}

<SettingsModal {settings} syncNote={kept ? 'Kept on this device' : 'Not all kept: lasts until this page closes'} desktop={wide} showPush={false} showTheme={false} onchange={change} {onclose}>
  <div class="company-settings">
    {@render notice()}
    {#if !commander}<p class="muted">Only the commander changes automatic starts and the goal limit.</p>{/if}
    <section aria-label="Automatic starts">
      {#if seat}{@const { enabled, skip } = seat}
        {@render toggle('starts', 'Automatic starts', enabled, '', () => saveSeat('starts', !enabled, `automatic starts ${enabled ? 'off' : 'on'}`, { enabled: !enabled }))}
        {#each every.agents.length ? [every, ...machines] : machines as m (m.host)}
          {#if unnamed(m)}<SettingRow title={m.host} said="Not read yet, so its CLIs cannot be switched here." />{:else}
            {@const off = (cli: string) => skip.includes(cli) || skip.includes(`${cli}@${m.host}`)}{@const all = m === every}
            <details bind:open={() => edits.opened[m.host] ?? (!all && machines.length === 1), open => edits.opened[m.host] = open}>
              <summary><span>{all ? 'Every machine' : m.host}<small>{m.agents.some(a => !off(a.name)) ? `On: ${m.agents.filter(a => !off(a.name)).map(a => a.label).join(', ')}` : 'Every CLI is off'}</small></span></summary>
              {#each m.agents as a (a.name)}{@const entry = all ? a.name : `${a.name}@${m.host}`}{@const fixed = !all && skip.includes(a.name)}{@const why = verdict({ ...a, availability: a.availability === 'Skipped' ? 'Fit' : a.availability }, undefined)[0]}
                {@const shown = edits.saving?.id === entry ? !!edits.saving.value : !off(a.name)}
                <div class="cli-row">
                  <SettingRow title={a.label} {...status(entry, fixed ? 'Off on every machine, see above.' : !all && !off(a.name) && why ? `May not start: ${why}` : '')}>
                    <div class="cli-controls">
                      {@render models(a.name, a.label, a.model, a.model_note, entry, fixed)}
                      <button type="button" role="switch" aria-label={a.label + ` on ${m.host}`} aria-checked={shown} disabled={locked || fixed} onclick={() => { edits.removed = [...edits.removed, ...within(entry)]; saveSeat(entry, off(a.name), `${a.name} ${off(a.name) ? 'on' : 'off'} at ${m.host}`, put(entry, !off(a.name))); }}>{shown ? 'On' : 'Off'}</button>
                    </div>
                  </SettingRow>
                </div>
              {/each}
            </details>
          {/if}
        {/each}
        {#each [...new Set([...loose, ...edits.removed])].sort() as entry (entry)}{@const gone = !skip.includes(entry)}{@const [cli, host] = entry.split('@')}{@const everywhere = !!host && skip.includes(cli!)}{@const label = machines[0]?.agents.find(a => a.name === cli)?.label ?? cli}
          <SettingRow title={`${label} ${gone ? 'was' : 'is'} off on ${host ?? 'every machine'}`} {...status(entry, gone ? everywhere ? 'Off on every machine now, see above.' : 'Removed.' : loose.includes(entry) && host ? machines.some(unnamed) ? 'Its machine is not read yet.' : 'Turns nothing off: unknown machine.' : '')}><button type="button" aria-label={`${gone ? 'Put back' : 'Remove'} ${entry}`} disabled={locked || everywhere} onclick={() => { edits.removed = [...edits.removed, entry]; saveSeat(entry, true, `${gone ? 'put back' : 'remove'} ${entry}`, put(entry, gone)); }}>{gone ? 'Put back' : 'Remove'}</button></SettingRow>
        {/each}
      {:else}<SettingRow title="Automatic starts" said="Not read yet." />{/if}
    </section>
    {#if goals}{@const { limit, open } = goals}{@const value = edits.saving?.id === 'limit' ? Number(edits.saving.value) : limit}
      <SettingRow title="Goal limit" {...status('limit', `${open} open now${open >= limit ? '; no new goal can start' : ''}`)}>
        <button type="button" aria-label="Lower the goal limit" disabled={locked || value <= 1} onclick={() => step(limit - 1)}>−</button><output aria-label="Goal limit">{value}</output><button type="button" aria-label="Raise the goal limit" disabled={locked || value >= 100} onclick={() => step(limit + 1)}>+</button>
      </SettingRow>
    {:else}<SettingRow title="Goal limit" said="Not read yet." />{/if}
    {#if commander}<PushSettings {endpoint} {root} {token} overlord={data.overlord ?? undefined} />{/if}
    <SettingRow title="Colour mode" said={theme && !themeKept() ? 'Not kept: lasts until this page closes.' : ''}><select aria-label="Colour mode" bind:value={() => theme, next => { chooseTheme(next); theme = next; }}><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></SettingRow>
    <SettingRow title={`Connected as ${actorName(data, data.actor)}`}><button type="button" onclick={disconnect}>Disconnect</button></SettingRow>
    <section>
      <details><summary>About this page</summary><p>Client release <code>{version}</code></p>{#if data.installed}<p>Installed build <span data-installed><code>{data.installed.rev.slice(0, 8)}</code>, {data.installed.confirmed ? 'confirmed by its measured start' : 'start not confirmed'}. Accepted work may not be in it yet.</span></p>{/if}{#if !wide}<ViewportReading />{/if}</details>
      <details ontoggle={e => { if (e.currentTarget.open && !full) whole(); }}><summary>People &amp; responsibility</summary>
        {#if full}
          <p>Company lead: {main?.session ? actorName(full, main.session) : 'No active owner'}</p>{#if main}<p class="muted">{main.reason} · binding {main.generation} · {main.sessions.length} enrolled sessions</p>{/if}
          <details><summary>Registered sessions</summary>{#each full.sessions as session (session.id)}<p>{session.label} · {session.engine}</p><p class="muted"><code>{session.provider_session}</code></p>{/each}</details>
          <details><summary>Standing and direct authority</summary>
            {#each full.commissions as c}<p>{c.role} · {c.revoked_at ? 'revoked' : 'active'} · {c.capabilities.join(', ')}</p><p class="muted">{c.reason}</p>{/each}
            {#each full.grants as grant}<p>{actorName(full, grant.session)} · <code>{grant.session}</code> · {grant.revoked_at ? 'revoked' : 'direct grant'}</p><p class="muted">{grant.reason}</p>{/each}
          </details>
        {:else}<p class="muted">Not read yet.</p>{/if}
      </details>
    </section>
  </div>
</SettingsModal>

<style>
  .company-settings { font-size: var(--fs-body); overflow-wrap: anywhere; }
  .company-settings > :global(.notice-item) { position: sticky; top: 0; z-index: 1; }
  .company-settings > :global(* + *) { margin-top: var(--g3); padding-top: var(--g3); border-top: 1px solid var(--line); }
  .company-settings :global(summary) { display: flex; align-items: center; gap: var(--g2); min-height: var(--tap); cursor: pointer; }
  .company-settings :global(details > :not(summary)) { margin-left: var(--g7); }
  .cli-row { display: grid; gap: var(--g0); }
  .cli-row :global(.row) { min-height: var(--tap); }
  .cli-controls { display: flex; align-items: center; gap: var(--g1); flex-wrap: nowrap; justify-content: flex-end; }
  .model-button { font-size: 16px; line-height: 1.3; text-align: start; min-height: var(--tap); max-inline-size: var(--width-capacity-label); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .models-editor { grid-column: 1 / -1; display: grid; gap: var(--g1); padding: var(--g1) 0 var(--g2); }
  .model-note { margin: 0; color: var(--dim); font-size: var(--fs-ui); }
  .model-row { display: flex; gap: var(--g1); align-items: center; }
  .model-row input { flex: 1; min-width: 0; font-size: 16px; min-height: var(--tap); padding-inline: var(--g2); }
  .model-row button, .model-actions button { min-height: var(--tap); min-width: var(--tap); }
  .model-actions { display: flex; flex-wrap: wrap; gap: var(--g1); }
  .company-settings :global(p) { margin: var(--g2) 0; }
  small { display: block; margin-top: var(--g0); font-size: var(--fs-ui); color: var(--dim); }
  @media (max-width: 650px), (pointer: coarse) { :global(.settings-backdrop .settings-dialog.settings-dialog :is(button, select, input)) { min-width: var(--tap); min-height: var(--tap); } }
</style>
