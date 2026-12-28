<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte';
  import SettingsModal from '../../../vendor/overlord/web/src/SettingsModal.svelte';
  import { loadLocalSettings, pushSettingsToHosts, saveLocalSettings, type AppSettings } from '../../../vendor/overlord/web/src/settings';
  import Notice from '../shared/Notice.svelte';
  import PushSettings from './PushSettings.svelte';
  import SettingRow from './SettingRow.svelte';
  import ViewportReading from './ViewportReading.svelte';
  import { elapsed } from '../shared/basics.ts';
  import { verdict } from '../worker/readiness.ts';
  import type { SettingEdits } from './settingEdits.svelte.ts';
  import { chooseTheme, storedTheme, themeKept, type Theme } from './theme.ts';
  import { actorName } from '../threads/threads.ts';
  import { isFirst, type First, type Workspace } from './workspace.ts';
  import type { Machine } from '../worker/readiness.ts';

  let { data, edits, settings = $bindable(), root, endpoint, token, wide, online, version, now = Date.now(), notice, whole, disconnect, onclose }: {
    data: First | Workspace; edits: SettingEdits; settings: AppSettings; root: string; endpoint: string; token: string; wide: boolean; online: boolean; version: string; now?: number; notice: Snippet;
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
    void edits.save(id, value, what, { operation: 'seat_loop', enabled, skip, ...next, expected });
  }
  const within = (entry: string) => seat!.skip.filter(e => e.startsWith(`${entry}@`));
  const put = (entry: string, listed: boolean) => ({ skip: listed ? [...seat!.skip.filter(e => !within(entry).includes(e)), entry] : seat!.skip.filter(e => e !== entry) });
  function setHost(m: Machine, on: boolean) {
    const owned = new Set(m.agents.map(a => `${a.name}@${m.host}`));
    const kept = seat!.skip.filter(e => !owned.has(e));
    const skip = on ? kept : [...kept, ...m.agents.filter(a => !seat!.skip.includes(a.name)).map(a => `${a.name}@${m.host}`)];
    saveSeat(`host:${m.host}`, on, `${on ? 'enable' : 'disable'} ${m.host}`, { skip });
  }
  const checkSummary = (m: Machine) => m.checked_at == null ? 'never checked' : m.checked_at > now ? 'check time ahead' : `last checked ${elapsed(m.checked_at, now)} ago`;
  const checkAction = (m: Machine) => m.checked_at == null
    ? `Start the worker service or import a survey on ${m.host}.`
    : m.checked_at > now
      ? `The check time is ahead of this board's clock. Check the clocks on ${m.host} and this device, and the worker service on ${m.host}.`
      : m.local
        ? `The last check expired or clocks disagree. Its worker loop may have stopped. Check the worker service on ${m.host}.`
        : `The last check expired or clocks disagree. Its worker loop may have stopped, ${m.host} may be offline, or survey import may have stopped. Check the worker service on ${m.host} and survey import on the controller.`;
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

<SettingsModal {settings} syncNote={kept ? 'Kept on this device' : 'Not all kept: lasts until this page closes'} desktop={wide} showPush={false} showTheme={false} onchange={change} {onclose}>
  <div class="company-settings">
    {@render notice()}
    {#if !commander}<p class="muted">Only the commander changes automatic starts and the goal limit.</p>{/if}
    <section aria-label="Automatic starts">
      {#if seat}{@const { enabled, skip } = seat}
        {@render toggle('starts', 'Automatic starts', enabled, '', () => saveSeat('starts', !enabled, `automatic starts ${enabled ? 'off' : 'on'}`, { enabled: !enabled }))}
        {#each every.agents.length ? [every, ...machines] : machines as m (m.host)}
          {#if unnamed(m)}<SettingRow title={m.host} said="Not read yet, so its CLIs cannot be switched here." />{:else}
            {@const off = (cli: string) => skip.includes(cli) || skip.includes(`${cli}@${m.host}`)}{@const all = m === every}{@const anyOn = m.agents.some(a => !off(a.name))}{@const allFixed = !all && m.agents.length > 0 && m.agents.every(a => skip.includes(a.name))}
            <details bind:open={() => edits.opened[m.host] ?? (!all && machines.length === 1), open => edits.opened[m.host] = open}>
              <summary><span>{all ? 'Every machine' : m.host}<small>{all ? (anyOn ? `On: ${m.agents.filter(a => !off(a.name)).map(a => a.label).join(', ')}` : 'Every CLI is off') : !m.fresh ? `${anyOn ? '' : 'Every CLI is off · '}${checkSummary(m)}` : anyOn ? `On: ${m.agents.filter(a => !off(a.name)).map(a => a.label).join(', ')}` : 'Every CLI is off'}</small></span></summary>
              {#if !all}
                {#if !m.fresh}<SettingRow title="No current check" said={checkAction(m)} />{/if}
                {@render toggle(`host:${m.host}`, `Start on ${m.host}`, anyOn, allFixed ? 'Off on every machine, see above.' : !anyOn && m.agents.some(a => skip.includes(a.name)) ? 'A CLI turned on everywhere later can still start here.' : '', () => setHost(m, !anyOn), allFixed)}
              {/if}
              {#each m.agents as a (a.name)}{@const entry = all ? a.name : `${a.name}@${m.host}`}{@const fixed = !all && skip.includes(a.name)}{@const why = verdict({ ...a, availability: a.availability === 'Skipped' ? 'Fit' : a.availability }, undefined)[0]}
                {@render toggle(entry, a.label, !off(a.name), fixed ? 'Off on every machine, see above.' : !all && !m.fresh ? '' : !all && !off(a.name) && why ? `May not start: ${why}` : '', () => { edits.removed = [...edits.removed, ...within(entry)]; saveSeat(entry, off(a.name), `${a.name} ${off(a.name) ? 'on' : 'off'} at ${m.host}`, put(entry, !off(a.name))); }, fixed, ` on ${m.host}`)}
                {#if all}{@const id = `models ${a.name}`}{@const list = (seat.models?.[a.name] ?? []).join(', ')}
                  <div class="models">
                    {#if edits.failed(id)}<Notice id="setting-not-saved" tag="small" class="failed">{edits.failed(id)}</Notice>{:else}<small>{edits.saving?.id === id ? 'Saving…' : 'Models, first choice first'}</small>{/if}
                    <textarea aria-label={`Models for ${a.label}`} rows={Math.ceil(list.length / 34) || 1} value={list} placeholder={a.name === 'opencode' ? 'None, so no automatic start' : a.name === 'pi' ? 'At least one is needed' : 'CLI default'} readonly={locked} autocapitalize="off" autocomplete="off" spellcheck="false" onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); e.currentTarget.blur(); } }} onchange={e => saveSeat(id, true, `${a.name} models`, { models: { [a.name]: e.currentTarget.value.split(',').map(model => model.trim()).filter(Boolean) } })}></textarea>
                  </div>
                {/if}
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
  .models { display: grid; gap: var(--g1); padding-bottom: var(--g3); }
  .models textarea { min-height: var(--tap); padding: var(--g2); font-size: 16px; line-height: 1.4; resize: none; }
  .models :global(.failed) { font-size: var(--fs-ui); color: var(--err); }
  .company-settings :global(p) { margin: var(--g2) 0; }
  small { display: block; margin-top: var(--g0); font-size: var(--fs-ui); color: var(--dim); }
  @media (max-width: 650px), (pointer: coarse) { :global(.settings-backdrop .settings-dialog.settings-dialog :is(button, select, input)) { min-width: var(--tap); min-height: var(--tap); } }
</style>
