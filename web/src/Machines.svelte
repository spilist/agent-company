<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import AgentLabel from '../../vendor/overlord/web/src/AgentLabel.svelte';
  import { parentTitle, type Listing, type Machine, type MachineMember, type MachineWork } from './workspace.ts';
  import Notice from './Notice.svelte';
  let { data, open, summary, evidence, credit, statusOverride, reach = '', token = '' }: { data: Listing; summary?: Snippet<[string]>; evidence?: Snippet<[Machine, string]>; credit?: Snippet<[Machine, string]>; statusOverride?: (m: Machine, cli: string) => [string, string] | undefined; open: (id: string) => void; reach?: string; token?: string } = $props();
  type Agent = Machine['agents'][number];
  const pickup = { off: 'Auto off', unobserved: 'Auto unconfirmed', test_only: 'Auto tested', in_use: 'Auto in use' };
  const reason: Record<string, [string, string]> = {
    Fit: ['Ready', 'Login, model, monitoring and quota checks passed.'],
    Skipped: ['Skipped', 'Excluded for this machine or for every machine in Settings → Seat loop.'],
    'Unreadable configuration': ['Config', 'Could not read the worker configuration.'],
    'Disabled, account mismatch or invalid model': ['Config', 'Check the enabled CLI, account and model.'],
    'No free-first model pair': ['Config', 'Upgrade older workers and set the free-first OpenCode model pair on this machine.'],
    'Observer unknown': ['Unknown', 'Could not check session monitoring.'],
    'Observer unavailable': ['Untracked', 'Overlord cannot monitor this CLI.'],
    'Quota unknown': ['No data', 'No quota reading is available for this account.'],
    'Quota expired': ['Expired', 'The quota reading expired. A fresh check is needed.'],
    'Quota exhausted': ['At limit', 'The usage limit has been reached. Wait for the quota to reset.'],
    'Stale or clock mismatch': ['Stale', 'The check expired or the machine clocks disagree.'],
    'No reading': ['No data', 'No current CLI check is available.']
  };
  const stamp = (at: number | string) => new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  const day = (at: string) => new Date(at).toLocaleDateString(undefined, { month: 'numeric', day: 'numeric' });
  const origin = (work: MachineWork) => work.seat_start ? 'Automatic' : work.seat_start == null ? 'Start unknown' : '';
  const serviceMissing = (a: Agent) => a.availability === 'CLI not found by the service';
  const machines: Machine[] = $derived(data.seat?.machines ?? []);
  const local = $derived(machines.find(m => m.local));
  const hasEvidence = (m: Machine) => m.fresh || m.agents.some(a => a.last || a.test);
  const columns = $derived(machines.filter(hasEvidence));
  const rows = $derived([...new Map(columns.flatMap(m => m.agents
    .filter(a => a.last || a.test || serviceMissing(a) || a.profile)
    .map(a => [a.name, a.label] as const)))]);
  const priority = (cli: string) => cli === 'pi' ? 0 : cli === 'agy' ? 1 : 2;
  const ordered = $derived(summary ? rows.toSorted(([a], [b]) => priority(a) - priority(b)) : rows);
  let selected = $state<{ host: string; cli?: string } | 'help'>();
  const selection = $derived(selected === 'help' ? undefined : selected);
  const host = $derived(machines.find(m => m.host === selection?.host));
  const cell = (m: Machine, cli: string) => m.agents.find(a => a.name === cli && (a.profile || a.last || a.test || serviceMissing(a)));
  const cliName = $derived(selection?.cli);
  const agent = $derived(host && cliName && rows.some(([cli]) => cli === cliName) ? cell(host, cliName) : undefined);
  $effect(() => {
    if (selection && (!host || (cliName && !agent))) selected = undefined;
  });

  type Pane = { pane: string; agent: string; state: string; sessions?: string[]; input?: boolean; receiver?: string; problem?: string; missing?: string[] };
  type Reach = { host: string; at: number; reached?: boolean; error?: string | null; strangers?: Pane[]; request?: Kept | null; refusal?: Kept | null; problem?: string; failed?: { at: number; problem: string } };
  type Kept = { ok: boolean; problem: string | null; at: number; age_seconds: number; act?: string; reason?: string; task?: string };
  let reading = $state<Reach>();
  const reachHost = $derived(reach && data.actor === 'commander' && selection && !selection.cli ? selection.host : '');
  const reachKey = $derived(`${host?.checked_at}|${data.seat?.version}`);
  $effect(() => {
    const name = reachHost;
    void reachKey;
    if (!name) return;
    let stopped = false;
    let busy = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let limit: ReturnType<typeof setTimeout> | undefined;
    let one: AbortController | undefined;
    async function read() {
      clearTimeout(timer);
      if (stopped || busy || document.hidden) return;
      busy = true;
      one = new AbortController();
      limit = setTimeout(() => one?.abort(), 10000);
      let next: Reach;
      try {
        const response = await fetch(`${reach}?host=${encodeURIComponent(name)}`, { headers: { Authorization: `Bearer ${token}` }, signal: one.signal });
        const body = await response.json().catch(() => null);
        const row = body?.hosts?.[0];
        next = !response.ok || !row ? { host: name, at: Date.now(), problem: body?.problem ?? body?.error ?? 'The reading failed.' }
          : { host: name, at: Date.now(), reached: row.reached, error: row.error, request: row.settings?.peer_request, refusal: row.settings?.peer_refusal, strangers: (row.panes ?? []).filter((p: Pane) => p.missing || (p.sessions?.length && !p.input)) };
      } catch { next = { host: name, at: Date.now(), problem: 'The reading failed.' }; }
      clearTimeout(limit);
      busy = false;
      if (stopped) return;
      const last = reading;
      reading = next.problem && last?.host === name && !last.problem ? { ...last, request: undefined, refusal: undefined, failed: { at: next.at, problem: next.problem } } : next;
      timer = setTimeout(() => void read(), 30000);
    }
    const visible = () => void read();
    document.addEventListener('visibilitychange', visible);
    void read();
    return () => { stopped = true; clearTimeout(timer); clearTimeout(limit); one?.abort(); document.removeEventListener('visibilitychange', visible); };
  });
  $effect(() => { if (reading && reading.host !== reachHost) reading = undefined; });

  let panel: HTMLDivElement;
  $effect(() => {
    if (selected) panel.querySelector('section')?.scrollIntoView({ block: 'start' });
  });
  $effect.pre(() => {
    const focused = panel?.querySelector<HTMLButtonElement>('[data-machine]:focus');
    const machine = machines.find(m => m.host === focused?.dataset.machine);
    if (!focused || !machine) return;
    void tick().then(() => {
      if (!focused.isConnected && document.activeElement === document.body) {
        panel?.querySelector<HTMLButtonElement>(`[data-machine="${CSS.escape(machine.host)}"]`)?.focus();
      }
    });
  });

  const moves = { portable: 'Can move', fixed: 'Stays in place', unknown: 'Mobility unknown' };
  function about(m: Machine): string[] {
    const f = m.facts;
    if (!f) return [];
    const power = f.power === 'ac' ? (f.charging ? 'On AC, charging' : 'On AC') : f.power === 'battery' ? 'On battery' : '';
    const role = f.intent === 'ignored' ? 'Declaration ignored (other host or unreadable)'
      : f.server === true ? 'Server (declared)' : f.server === false ? 'Not a server (declared)' : '';
    return [moves[f.mobility], power, role, m.local ? 'Runs this workspace (observed)' : ''].filter(Boolean);
  }

  function status(a: Agent): [string, string] {
    if (serviceMissing(a)) return ['CLI error', 'The service could not find ' + a.name + '. Check the Overlord service PATH.'];
    if (a.profile === 'login_required') return ['Login needed', 'That machine is not signed in to ' + a.name + '. Use the board login decision to sign in on that machine. The next status check closes it.'];
    if (a.profile === 'missing') return ['Missing', 'The worker could not find ' + a.name + ' on its PATH, nor through the login shell, which is asked only when SHELL names sh, bash, zsh, dash or ksh.'];
    if (a.profile === 'unresolved') return ['Profile?', 'The profile set for ' + a.name + ' on that machine cannot be read: it needs a NAME.config.toml or a [profiles] entry of that name. Nothing starts on the default sign-in instead.'];
    if (a.profile === 'auth') return ['Profile?', 'The profile set for ' + a.name + ' on that machine uses an authentication method other than env_key, or another provider, endpoint or credential setting ac cannot bind to an account. Nothing starts.'];
    if (a.profile === 'own') return ['Profile?', 'The own login route of ' + a.name + ' on that machine is overridden in config.toml by a profile, provider, endpoint, login or workspace setting, so ac cannot verify it as its own login. Nothing starts until the override is removed or that profile is chosen.'];
    if (a.profile === 'unchosen') return ['Profile?', 'That machine has ' + a.name + ' profiles, or a config.toml that cannot be read, and ac is told none. Set AC_WORKER_PROFILE_' + a.name.toUpperCase() + ' in its service or tick environment to the profile to run, or to - for the default sign-in. Nothing starts until then.'];
    if (a.profile === 'keyless') return ['Key?', 'The provider key of the ' + a.name + ' profile is not readable in the ac vault of that machine. There, import a .env that sets its variable with: ac vault import ac worker-' + a.name + '. Use one line, bare or in plain quotes without a backslash.'];
    if (a.profile === 'go_login') return ['Go login', 'Signed in to Go. Usage unavailable.'];
    if (a.profile === 'unverified') return ['Login?', 'Could not verify the CLI login.'];
    if (a.name === 'opencode' && a.availability === 'Fit') return ['Ready', 'Eligible for a free start. The worker checks the model list at launch and enables Go only with verified credit.'];
    if (a.name === 'pi' && a.route && !a.route.readable && a.availability === 'Fit') return ['Ready', 'It starts under this machine\'s account allowlist; OpenGateway credits are shown separately below.'];
    if (a.route && !a.route.readable && a.availability === 'Fit') return ['Ready', 'It starts without a usage reading because that machine\'s allowlist names the profile\'s account.'];
    if (a.route && a.availability === 'Profile not allowed') return ['Not allowed', 'This profile has no usage reading. To allow starts without one, add the account that ac worker list shows on that machine to its worker-agents.json as an enabled entry.'];
    return reason[a.availability] ?? ['Unknown', a.availability];
  }
  const kindName = { log: 'turn log', cpu: 'own processes', head: 'commit', turn: 'agent turn' };
  const classes = { running: 'Working', unknown: 'Progress unknown', candidate: 'Stall candidate', recovered: 'Recovered' };
  function span(ms: number): string {
    const minutes = Math.max(0, Math.round(ms / 60000));
    return minutes < 60 ? minutes + ' min' : Math.floor(minutes / 60) + ' h ' + (minutes % 60) + ' min';
  }
  function progress(member: MachineMember): string {
    const kinds = member.kinds.map(k => kindName[k]).join(', ') || 'start of this claim';
    const last = 'last advanced ' + stamp(member.advanced_at) + ' (' + kinds + ')';
    const read = 'read ' + stamp(member.sampled_at);
    if (member.class === 'unknown') return member.sampled_at ? [last, read].join(' · ') : 'not read yet';
    return [last, 'unchanged ' + span(member.sampled_at - member.advanced_at) + ' when read', read].join(' · ');
  }
  const stalled = (m: Machine) => (m.members ?? []).filter(x => x.class === 'candidate' && x.sortie).length;
  const route = (a: Agent) => a.route ? 'Profile ' + a.route.profile + ' · provider ' + a.route.provider + (a.route.readable ? '' : a.name === 'pi' ? ' bills it; starts follow the account allowlist and OpenGateway credits are read' : ' bills it, so ac cannot read its usage') : '';
  function shown(m: Machine, a: Agent): [string, string] {
    const base = status(a);
    return (base[0] === 'Ready' ? statusOverride?.(m, a.name) : undefined) ?? base;
  }
</script>

{#snippet report(work: MachineWork, label: string)}
  {@const thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === work.task) ?? data.labels?.threads.find(t => t.task === work.task) ?? data.labels?.tasks.find(t => t.open && t.id === work.task)}
  <div>
    {[label, stamp(work.reported_at), origin(work)].filter(Boolean).join(' · ')}
    {#if thread}
      <button class="link" title={work.report} onclick={() => open(thread.id)}>{parentTitle(data, { kind: 'task', id: work.task })}</button>
    {:else}
      {work.task}
    {/if}
  </div>
{/snippet}

{#snippet member(m: MachineMember)}
  {@const thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === m.task) ?? data.labels?.threads.find(t => t.task === m.task) ?? data.labels?.tasks.find(t => t.open && t.id === m.task)}
  <li class:warn={m.class === 'candidate' && m.sortie}>
    <strong>{classes[m.class]}</strong>
    · slot {m.slot} · {m.agent ?? 'CLI unknown'}{m.name ? ' · ' + m.name : ' · cron turn'}
    {#if m.task}· {#if thread}<button class="link" onclick={() => open(thread.id)}>{parentTitle(data, { kind: 'task', id: m.task })}</button>{:else}{m.task}{/if}{#if !m.sortie} (no current take){/if}{/if}
    · {progress(m)}
  </li>
{/snippet}

{#snippet machine(m: Machine)}
  {@const active = host === m && !cliName}
  {@const issue = m.checked_at == null ? 'No reading' : 'Stale'}
  <button class="host" data-machine={m.host} aria-pressed={active} onclick={() => selected = active ? undefined : { host: m.host }}
    aria-label={m.host + ' ' + (m.fresh && m.checked_at ? 'Checked ' + stamp(m.checked_at) : issue)}>
    <strong>{m.host}</strong>{#if !m.fresh}<span>{issue}</span>{:else if stalled(m)}<span class="stall">{stalled(m)} stall?</span>{/if}
  </button>
{/snippet}

<div class="machines" bind:this={panel}>
  {#if machines.length}
    <div class="grid">
      <table class:many={columns.length > 3} aria-label="Machines and CLIs">
        <thead><tr>
          <th scope="col">
            <button class="help" aria-expanded={selected === 'help'} onclick={() => selected = selected === 'help' ? undefined : 'help'}>
              Auto {data.seat?.enabled ? 'on' : 'off'}
              <svg role="img" aria-label="About readiness and automatic starts" viewBox="0 0 20 20"><circle cx="10" cy="10" r="8"/><path d="M7.5 7.5a2.5 2.5 0 1 1 4 2c-1 .7-1.5 1.1-1.5 2M10 14v.1"/></svg>
            </button>
          </th>
          {#each columns as m (m.host)}
            <th scope="col">{@render machine(m)}</th>
          {/each}
        </tr></thead>
        <tbody>
          {#each ordered as [cli, label] (cli)}
            <tr><th scope="row" aria-label={label}><AgentLabel agent={cli} title={label} />{@render summary?.(cli)}</th>
              {#each columns as m, col (m.host)}
                {@const a = cell(m, cli)}
                <td>
                  {#if a}
                    {@const [state, explanation] = shown(m, a)}
                    {@const description = [m.host + ' ' + label, state, a.last ? ['Last report ' + stamp(a.last.reported_at), origin(a.last)].filter(Boolean).join(' · ') : a.test ? 'Test only' : '', pickup[a.pickup]].filter(Boolean).join(', ')}
                    <button data-credit-cell={`${m.host}:${cli}`} aria-pressed={host === m && agent === a} aria-label={description} aria-describedby={evidence ? `limit-${col}-${cli}` : undefined} title={explanation}
                      class:warn={serviceMissing(a) || a.availability === 'Quota exhausted' || state === 'Credits failed' || state === 'Suspended' || state === 'No credit' || state === 'Limit exhausted'} class:ready={state === 'Ready'}
                      onclick={() => selected = host === m && agent === a ? undefined : { host: m.host, cli }}>
                      {state}
                      {#if evidence}<span id={`limit-${col}-${cli}`}>{@render evidence(m, cli)}</span>{/if}
                      {#if a.last}<time datetime={a.last.reported_at}>{#if a.last.seat_start}<span class="auto" aria-hidden="true">↻</span>{/if}{day(a.last.reported_at)}</time>{/if}
                    </button>
                  {/if}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if !rows.length}<p>No current CLI readings to show.</p>{/if}
    {#each machines.filter(m => !hasEvidence(m)) as m (m.host)}
      <div class="unread">{@render machine(m)}</div>
    {/each}
    {#if selected === 'help'}
      <section aria-label="About readiness">
        <p><strong>Ready</strong> means the CLI passed its checks. Dates show the last report, excluding tests. <strong>↻</strong> marks a report from an automatic start.</p>
        <p><strong>Auto in use</strong> needs a seat loop observed running now, which this workspace sees only on <strong>{local?.host ?? 'the local machine'}</strong>. A peer's timer is not observed, so a peer never shows Auto in use; there <strong>Auto unconfirmed</strong> means no current evidence, not a failure. Turn Auto on or off in Settings → Seat loop.</p>
        <p>Select a machine or status for details.</p>
      </section>
    {:else if host}
      <section aria-label={agent ? 'CLI details' : 'Machine details'}>
        <strong>{host.host}{agent ? ' · ' + agent.label + ' · ' + shown(host, agent)[0] : ''}</strong>
        {#if agent}
          <p>{shown(host, agent)[1]}</p>
          {#if agent.route}<p>{route(agent)}</p>{/if}
          {#if credit}{@render credit(host, agent.name)}{/if}
        {:else if host.local && host.checked_at == null}
          <p>The workspace has no local CLI check. Check the connection to Overlord.</p>
        {:else if host.checked_at == null}
          <p>Overlord lists this machine, but the workspace has no CLI survey for it. The operator can import its survey to show availability.</p>
        {:else if !host.fresh}
          <Notice id="machines-stale" class="machine-line line-stale">The last check expired or the machine clocks disagree.</Notice>
        {:else}
          {@const missing = host.agents.filter(a => a.profile === 'missing').map(a => a.label)}
          {#if missing.length}<Notice id="machines-pane-problem" class="machine-line">Missing from PATH and login shell · {missing.join(', ')}</Notice>{/if}
        {/if}
        {#if !agent && host.facts}
          {#if host.facts.fresh}<p>{about(host).join(' · ')}</p>
          {:else}<Notice id="machines-stale" class="machine-line line-stale">{about(host).join(' · ')}</Notice>{/if}
        {:else if !agent && host.checked_at != null}<Notice id="machines-stale" class="machine-line line-stale">Host facts not reported</Notice>{/if}
        <div class="meta">
          {#if agent}{pickup[agent.pickup]}{:else}{host.local ? 'Local' : 'Peer'}{/if}
          {#if host.checked_at != null}<div>Checked {stamp(host.checked_at)}</div>{/if}
          {#if !agent && host.facts}<div>{host.facts.fresh ? 'Observed' : 'Stale, observed'} {stamp(host.facts.observed_at)}</div>{/if}
        </div>
        {#if !agent && host.members?.length}
          <ul class="members" aria-label="Members working here">{#each host.members as m (m.slot)}{@render member(m)}{/each}</ul>
        {/if}
        {#if reading?.host === host.host && !agent}
          <div aria-label="Sessions ac cannot reach">
            {#if reading.failed}<Notice id="machines-stale" class="machine-line line-stale">A later reading at {stamp(reading.failed.at)} failed: {reading.failed.problem} The sessions below were read before it, and what its worker loop last asked is not shown.</Notice>{/if}
            {#if reading.problem}<Notice id="machines-pane-problem" class="machine-line line-stale">{reading.problem}</Notice>
            {:else if !reading.reached}<Notice id="machines-pane-problem" class="machine-line line-stale">Overlord on this machine did not answer{reading.error ? ': ' + reading.error : ''}. Its sessions are unknown.</Notice>
            {:else if !reading.strangers?.length}<p>ac can reach every agent session Overlord shows here.</p>
            {:else}
              <p>ac sends these sessions nothing:</p>
              {#each reading.strangers as p (p.pane)}
                <details><summary>{p.agent} · {p.pane} · {p.state} · {p.sessions?.length ? 'registered as ' + p.sessions.join(', ') + ', ' + p.receiver : 'not registered'}</summary>{#each p.missing ?? [p.problem ?? p.receiver] as line}<Notice id="machines-pane-problem" class="machine-line">{line}</Notice>{/each}</details>
              {/each}
            {/if}
            {#if reading.request && !reading.request.ok}<Notice id="machines-pane-problem" class="machine-line line-stale">Its worker loop's last request at {stamp(reading.request.at)} failed: {reading.request.problem}</Notice>
            {:else if reading.request && reading.request.act}<p>Its worker loop's last request at {stamp(reading.request.at)}: {reading.request.act}{#if reading.request.reason} · {reading.request.reason}{/if}{#if reading.request.task} · {reading.request.task}{/if}</p>{/if}
            {#if reading.request && reading.request.ok && reading.request.age_seconds > 120 && !(reading.refusal && reading.refusal.age_seconds <= 120 && reading.refusal.at > reading.request.at)}<Notice id="machines-stale" class="machine-line line-stale">Its worker loop last asked the controller at {stamp(reading.request.at)}. A machine whose slots are all busy, or whose network is held, does not ask, so this alone does not show that it stopped.</Notice>{/if}
            {#if reading.refusal && reading.refusal.age_seconds <= 120}<Notice id="machines-pane-problem" class="machine-line line-stale">The controller refused one of its workers at {stamp(reading.refusal.at)}: {reading.refusal.problem}</Notice>{/if}
            <div class="meta">Read {stamp(reading.at)}</div>
          </div>
        {/if}
        {#if agent?.last}{@render report(agent.last, 'Last report')}{/if}
        {#if agent?.test}{@render report(agent.test, 'Test')}{/if}
      </section>
    {/if}
  {:else}
    <p>No CLI observations yet. Check the connection to Overlord.</p>
  {/if}
</div>

<style>
  .machines { padding: var(--g2) var(--g3) var(--g3); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); overflow-wrap: anywhere; }
  .grid { overflow-x: auto; container-type: inline-size; }
  table { width: 100%; table-layout: fixed; border-collapse: collapse; }
  th, td { padding: 0; text-align: left; font-weight: normal; }
  th:first-child { width: var(--width-quota-label); }
  @container (max-width: 278px) { th:not(:first-child) { width: var(--width-machine); } }
  .many th:not(:first-child) { width: var(--width-machine); }
  button { display: flex; align-items: center; justify-content: center; min-height: var(--g9); width: 100%; padding: 0; cursor: pointer; background: transparent; color: inherit; text-align: center; }
  .help { justify-content: flex-start; gap: var(--g1); }
  .help svg { width: var(--width-icon); height: var(--g8); stroke: currentColor; stroke-width: 1.4; stroke-linecap: round; fill: none; }
  .host, td button { flex-direction: column; line-height: 1.35; }
  th .host { padding-inline: var(--g0); }
  strong { color: var(--fg); }
  .ready { color: var(--fg-muted); }
  .warn, .stall { color: var(--err); }
  .members { display: grid; gap: var(--g1); margin: 0; padding: 0; list-style: none; font: var(--fs-body)/1.4 var(--sans); }
  .members button.link { display: inline; width: auto; min-height: 0; text-align: start; }
  table:has(time) td button { min-height: var(--g11); }
  time, .meta { color: var(--dim); }
  time { font-size: var(--fs-tag); }
  .auto { margin-inline-end: var(--g0); }
  button[aria-pressed="true"], button[aria-expanded="true"] { background: var(--surface-hi); }
  @media (hover: hover) and (pointer: fine) { button:hover:not([aria-pressed="true"], [aria-expanded="true"]) { background: var(--surface); } }
  button:focus-visible { outline-offset: calc(-1 * var(--g0)); }
  .unread .host { flex-direction: row; justify-content: space-between; gap: var(--g3); padding-inline: var(--g1); }
  .unread span { white-space: nowrap; }
  .grid + .unread, section { border-top: 1px solid var(--line); margin-top: var(--g1); padding-top: var(--g1); }
  section { display: grid; gap: var(--g1); color: var(--fg-muted); }
  section strong { font-size: var(--fs-ui); }
  section p { font: var(--fs-body)/1.4 var(--sans); }
  section :global(.machine-line) { font: var(--fs-body)/1.4 var(--sans); }
  section :global(.line-stale) { color: var(--dim); }
  .link { justify-content: flex-start; text-decoration: underline; }
  summary { cursor: pointer; color: var(--fg); }
  p { margin: 0; }
  @media (any-pointer: coarse) { button, table:has(time) td button { min-height: var(--tap); } }
</style>
