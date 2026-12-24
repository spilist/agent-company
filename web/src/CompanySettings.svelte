<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte';
  import SettingsModal from '../../vendor/overlord/web/src/SettingsModal.svelte';
  import { loadLocalSettings, pushSettingsToHosts, saveLocalSettings, type AppSettings } from '../../vendor/overlord/web/src/settings';
  import PushSettings from './PushSettings.svelte';
  import SettingRow from './SettingRow.svelte';
  import ViewportReading from './ViewportReading.svelte';
  import { lastChecked } from './blocked.ts';
  import { verdict } from './readiness.ts';
  import { chooseTheme, storedTheme, type Theme } from './theme';
  import { actorName, isFirst, type First, type Machine, type Workspace } from './workspace.ts';

  let { data, root, endpoint, token, wide, online, unsure, version, notice, save: send, whole, disconnect, onclose }: {
    data: First | Workspace; root: string; endpoint: string; token: string; wide: boolean; online: boolean; unsure: boolean; version: string; notice: Snippet;
    save: (command: Record<string, unknown>) => Promise<string>; whole: () => void; disconnect: () => void; onclose: () => void;
  } = $props();
  type Seat = { enabled: boolean; skip: string[]; version: number };

  const commander = $derived(data.actor === 'commander'), locked = $derived(!commander || !online || unsure);
  const full = $derived(isFirst(data) || data.scope ? undefined : data);
  const main = $derived(full?.commissions.find(c => c.role === 'main' && !c.revoked_at));
  let settings = $state<AppSettings>(loadLocalSettings()), theme = $state<Theme>(storedTheme());
  let saving = $state<Record<string, boolean>>({}), failures = $state<Record<string, { text: string; unsure: boolean }>>({});
  let opened = $state<Record<string, boolean>>({}), removed = $state<string[]>([]);
  let turn: Promise<unknown> = Promise.resolve();
  let mine = $state.raw<Seat>(), kept = $state.raw<{ before: number; limit: number }>(), wanted = $state<number>();
  let timer: ReturnType<typeof setTimeout> | undefined;

  const seat = () => mine && mine.version > (data.seat?.version ?? 0) ? mine : data.seat;
  const goals = $derived('wip' in data ? { limit: data.wip.max_open_goals, open: data.wip.open_goals } : data.home && { limit: data.home.stalled.wip_limit, open: data.home.stalled.wip_open });
  const limit = $derived(kept ? kept.limit : goals?.limit ?? 0);
  $effect(() => { if (kept && goals?.limit !== kept.before) kept = undefined; });
  const machines = $derived(data.seat?.machines ?? []);
  const unnamed = (m: Machine) => m.local && m.checked_at === null;
  const loose = $derived((seat()?.skip ?? []).filter(entry => { const host = entry.split('@')[1]; return !host || !machines.some(m => m.host === host && !unnamed(m)); }));
  const failed = (id: string) => failures[id] && (!failures[id].unsure || unsure) ? failures[id].text : '';
  const status = (id: string, said = '') => ({ said, saving: id in saving, failed: failed(id) });

  async function save(id: string, value: boolean, act: () => Promise<string>) {
    delete failures[id];
    saving[id] = value;
    const done = turn.then(act);
    turn = done;
    const text = await done;
    if (text) failures[id] = { text, unsure };
    delete saving[id];
  }
  function saveSeat(id: string, value: boolean, reason: string, edit: (seat: Seat) => Partial<Seat>) {
    void save(id, value, async () => {
      const { enabled, skip, version: expected } = seat()!, next = { enabled, skip, ...edit(seat()!) };
      const text = await send({ operation: 'seat_loop', ...next, reason: `Settings: ${reason}`, expected });
      if (!text) mine = { ...next, version: expected + 1 };
      return text;
    });
  }
  const drop = (entry: string) => ({ skip }: Seat) => ({ skip: skip.filter(e => e !== entry) });
  const add = (entry: string) => ({ skip }: Seat) => ({ skip: [...skip, entry] });
  function step(by: number) {
    wanted = (wanted ?? limit) + by;
    clearTimeout(timer);
    timer = setTimeout(saveLimit, 700);
  }
  function saveLimit() {
    clearTimeout(timer);
    const next = wanted, before = goals?.limit;
    if (next === limit) wanted = undefined;
    if (wanted === undefined || next === undefined || before === undefined || 'limit' in saving) return;
    void save('limit', true, async () => {
      const text = await send({ operation: 'wip', limit: next, reason: `Settings: goal limit ${next}` });
      if (!text) kept = { before, limit: next };
      wanted = undefined;
      return text;
    });
  }
  onDestroy(saveLimit);
  function change(next: AppSettings) {
    settings = next;
    saveLocalSettings(next);
    if (data.overlord) void pushSettingsToHosts([data.overlord], next);
  }
</script>

{#snippet toggle(id: string, title: string, on: boolean, said: string, act: () => void, fixed = false, host = '')}
  {@const shown = saving[id] ?? on}
  <SettingRow {title} {...status(id, said)}><button type="button" role="switch" aria-label={title + host} aria-checked={shown} disabled={locked || fixed || id in saving} onclick={act}>{shown ? 'On' : 'Off'}</button></SettingRow>
{/snippet}

<SettingsModal {settings} syncNote="" desktop={wide} showPush={false} showTheme={false} onchange={change} {onclose}>
  <div class="company-settings">
    {@render notice()}
    {#if !commander}<p class="muted">Only the commander changes automatic starts and the goal limit.</p>{/if}
    <section aria-label="Automatic starts">
      {#if seat()}{@const { enabled, skip } = seat()!}
        {@render toggle('starts', 'Automatic starts', enabled, data.seat ? lastChecked(data.seat) : '', () => saveSeat('starts', !enabled, `automatic starts ${enabled ? 'off' : 'on'}`, () => ({ enabled: !enabled })))}
        {#each machines as m (m.host)}
          {#if unnamed(m)}<SettingRow title={m.host} said="Not read yet, so its CLIs cannot be switched here." />{:else}
            {@const off = (cli: string) => skip.includes(cli) || skip.includes(`${cli}@${m.host}`)}
            <details bind:open={() => opened[m.host] ?? machines.length === 1, open => opened[m.host] = open}>
              <summary><span>{m.host}<small>{m.agents.some(a => !off(a.name)) ? `On: ${m.agents.filter(a => !off(a.name)).map(a => a.label).join(', ')}` : 'Every CLI is off'}</small></span></summary>
              {#each m.agents as a (a.name)}{@const entry = `${a.name}@${m.host}`}{@const why = verdict({ ...a, availability: a.availability === 'Skipped' ? 'Fit' : a.availability }, undefined)[0]}
                {@render toggle(entry, a.label, !off(a.name), skip.includes(a.name) ? 'Off on every machine, see below.' : !off(a.name) && why ? `Cannot start now: ${why}` : '', () => saveSeat(entry, off(a.name), `${a.name} ${off(a.name) ? 'on' : 'off'} at ${m.host}`, (off(a.name) ? drop : add)(entry)), skip.includes(a.name), ` on ${m.host}`)}
              {/each}
            </details>
          {/if}
        {/each}
        {#each [...new Set([...loose, ...removed])].sort() as entry (entry)}{@const gone = !skip.includes(entry)}{@const [cli, host] = entry.split('@')}{@const label = machines[0]?.agents.find(a => a.name === cli)?.label ?? cli}
          <SettingRow title={`${label} is off on ${host ?? 'every machine'}`} {...status(entry, gone ? 'Removed.' : host ? 'Turns nothing off: unknown machine.' : '')}><button type="button" aria-label={`${gone ? 'Put back' : 'Remove'} ${entry}`} disabled={locked || entry in saving} onclick={() => { removed = [...removed, entry]; saveSeat(entry, true, `${gone ? 'put back' : 'remove'} ${entry}`, (gone ? add : drop)(entry)); }}>{gone ? 'Put back' : 'Remove'}</button></SettingRow>
        {/each}
      {:else}<SettingRow title="Automatic starts" said="Not read yet." />{/if}
    </section>
    {#if goals}{@const value = wanted ?? limit}
      <SettingRow title="Goal limit" {...status('limit', `${goals.open} open now${goals.open >= limit ? '; no new goal can start' : ''}`)}>
        <button type="button" aria-label="Lower the goal limit" disabled={locked || 'limit' in saving || value <= 1} onclick={() => step(-1)}>−</button><output aria-label="Goal limit">{value}</output><button type="button" aria-label="Raise the goal limit" disabled={locked || 'limit' in saving || value >= 100} onclick={() => step(1)}>+</button>
      </SettingRow>
    {:else}<SettingRow title="Goal limit" said="Not read yet." />{/if}
    {#if commander}<PushSettings {endpoint} {root} {token} overlord={data.overlord ?? undefined} />{/if}
    <SettingRow title="Colour mode"><select aria-label="Colour mode" bind:value={() => theme, next => chooseTheme(theme = next)}><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></SettingRow>
    <SettingRow title={`Connected as ${actorName(data, data.actor)}`}><button type="button" onclick={disconnect}>Disconnect</button></SettingRow>
    <section>
      <details><summary>About this page</summary><p>Client release <code>{version}</code></p>{#if !wide}<ViewportReading />{/if}</details>
      <details ontoggle={e => { if (e.currentTarget.open && !full) whole(); }}><summary>People &amp; responsibility</summary>
        {#if full}
          <p>Company lead: {main?.session ? actorName(full, main.session) : 'No active owner'}</p>{#if main}<p class="muted">{main.reason} · binding {main.generation} · {main.sessions.length} enrolled sessions</p>{/if}
          <details><summary>Registered sessions</summary>{#each full.sessions as session (session.id)}<p>{session.label} · {session.engine}</p><p class="muted"><code>{session.provider_session}</code></p>{/each}</details>
          <details><summary>Standing and direct authority</summary>
            {#each full.commissions as c}<p>{c.role} · {c.revoked_at ? 'revoked' : 'active'} · {c.capabilities.join(', ')}</p><p class="muted">{c.reason}</p>{/each}
            {#each full.grants as grant}<p>{actorName(full, grant.session)} · <code>{grant.session}</code> · {grant.revoked_at ? 'revoked' : 'direct grant'}</p><p class="muted">{grant.reason}</p>{/each}
          </details>
        {:else}<p class="muted">Not read yet. Reading…</p>{/if}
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
  .company-settings :global(p) { margin: var(--g2) 0; }
  small { display: block; margin-top: var(--g0); font-size: var(--fs-ui); color: var(--dim); }
  @media (max-width: 650px), (pointer: coarse) { :global(.settings-backdrop .settings-dialog.settings-dialog :is(button, select, input)) { min-width: var(--tap); min-height: var(--tap); } }
</style>
