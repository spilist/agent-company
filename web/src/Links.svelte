<script lang="ts">
  import { untrack } from 'svelte';
  import { beforeNavigate, snapshot } from '$app/navigation';
  import { addressOf, fileLink, type Schedule, type Workspace } from './workspace.ts';
  import { documentAddress, documentPathOf } from './readerLinks.ts';
  import Publications from './Publications.svelte';
  import { browserTimings } from './browserTimings.svelte.ts';
  import Company from './Company.svelte';
  import Notice from './Notice.svelte';
  import { openLists, reopen } from './release.svelte.ts';
  const timings = browserTimings();
  const GITHUB = 'https://github.com/spilist/agent-company';
  let { data, root, zoom, read }: { read: (href: string, from: HTMLElement) => void; data: Workspace; root: string; zoom: (key: string) => void } = $props();
  type Folder = { children: Map<string, Folder>; files: { name: string; target?: string; text: string }[] };
  function folder(parent: Map<string, Folder>, name: string) {
    if (!parent.has(name)) parent.set(name, { children: new Map(), files: [] });
    return parent.get(name)!;
  }
  const groups = $derived.by(() => {
    const found = new Map<string, Workspace['links']>();
    const folders = new Map<string, Folder>();
    for (const link of data.links ?? []) {
      const path = documentPathOf(link);
      if (path && link.repository) {
        const [base, ...parts] = path.split('/');
        const name = parts.pop()!;
        let parent = folder(folders, link.repository + ' / ' + base);
        for (const part of parts) parent = folder(parent.children, part);
        const target = documentAddress(data, root, link.repository, path) ?? href(link);
        parent.files.push({ name, target, text: link.text });
        continue;
      }
      const group = link.repository && link.group !== 'Whiteboards' ? `${link.group} · ${link.repository}` : link.group;
      if (!found.has(group)) found.set(group, []);
      found.get(group)!.push(link);
    }
    const wiki = found.get('Wiki') ?? [];
    found.delete('Wiki');
    return { wiki, folders, others: [...found] };
  });
  const href = (link: Workspace['links'][number]) => link.board ? addressOf(data, root, link.board) : link.page ? root + link.page : link.path ? fileLink(data, link.path, location.href) : undefined;
  const inside = (e: MouseEvent, link: Workspace['links'][number]) => { if (!link.board || e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); zoom(link.board); };
  let reading: HTMLElement, section: HTMLElement;
  // Back may load the page again, so a saved visit also keeps the lists open when the page was left.
  type Visit = { actor: string; href: string; open?: ReturnType<typeof openLists> };
  let opened: Visit | undefined;
  // SvelteKit reports same-tab activation, including pointer clicks that never focus the link.
  beforeNavigate(navigation => {
    if (navigation.type !== 'link') return;
    const target = navigation.event.target;
    const link = target instanceof Element && target.closest('a');
    const href = link && reading.contains(link) && link.getAttribute('href');
    opened = href ? { actor: data.actor, href } : undefined;
  });
  function documentClick(e: MouseEvent & { currentTarget: HTMLAnchorElement }) {
    const link = e.currentTarget;
    if (e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey ||
        link.origin !== location.origin || link.pathname !== root || new URLSearchParams(link.search).get('read') !== 'file') return;
    e.preventDefault();
    read(link.href, link);
  }
  function restore(visit?: Visit) {
    opened = undefined;
    if (!visit || visit.actor !== data.actor) return;
    reopen(section, visit.open);
    const file = reading.querySelector<HTMLAnchorElement>(`a[href="${CSS.escape(visit.href)}"]`);
    if (!file) return;
    // Forward can leave this list again without another click.
    opened = { actor: visit.actor, href: visit.href };
    for (let parent = file.closest('details'); parent; parent = parent.parentElement?.closest('details') ?? null) parent.open = true;
    file.focus({ preventScroll: true });
    file.scrollIntoView({ block: 'center' });
  }
  snapshot({ id: 'document', capture: () => opened && { ...opened, open: openLists(section) }, restore });
  const perf = $derived(data.perf);
  const fmt = (seconds: number | null) => seconds === null ? 'no record' : seconds < 60 ? `${seconds}s` : seconds < 3600 ? `${Math.floor(seconds / 60)}m ${seconds % 60}s` : `${Math.floor(seconds / 3600)}h ${Math.floor(seconds % 3600 / 60)}m`;
  function unfinished({ status, last_started_at: from, last_finished_at: to, last_result: result }: Schedule) {
    if (status !== 'uncertain') return '';
    if (!to || (from && from > to)) return ' · a run started and has not finished';
    return /failed/i.test(result ?? '') ? '' : ' · an earlier run has not finished';
  }
  const vocabulary = $derived.by(() => { const link = (data.links ?? []).find(l => l.title === 'Company Vocabulary'); return link?.repository ? documentAddress(data, root, link.repository, documentPathOf(link) ?? '') : undefined; });
  const when = (at: string | null) => at ? at.slice(5, 16).replace('T', ' ') : 'no record';
</script>
<svelte:window onpageshow={event => { if (event.persisted) restore(opened); }} />
<section class="links" aria-label="Links" data-keep-open bind:this={section}>
  <h1>Links</h1>
  <nav aria-label="Reading" data-sveltekit-reload bind:this={reading}>
    <details open>
      <summary>Wiki</summary>
      <Publications {data} {root} links={groups.wiki} />
    </details>
    <details>
      <summary>Documents</summary>
      {#snippet branch(label: string, node: Folder, expanded = false)}
        <!-- Open only when first drawn: a refresh redraws the label and must not fold what the reader opened. -->
        <details {@attach details => { details.open = untrack(() => expanded); }}>
          <summary>{label}</summary>
          <div class="children">
            {#each node.children as [name, child] (name)}
              {@render branch(name, child)}
            {/each}
            {#each node.files as { name, target, text } (name)}
              {#if target}
                <a onclick={documentClick} class="document" href={target} aria-label={name} title={text}><u>{name}</u><span>{text}</span></a>
              {:else}
                <p class="document" title={text}><strong>{name}</strong><span>{text}</span></p>
              {/if}
            {/each}
          </div>
        </details>
      {/snippet}
      {#each groups.folders as [label, node] (label)}
        {@render branch(label, node, groups.folders.size === 1)}
      {:else}
        <p class="muted">{data.repositories.some(r => r.checkout) ? 'No documents listed.' : 'No repository checkout is available for documents.'}</p>
      {/each}
    </details>
  </nav>
  <Company {data} {root} {vocabulary} />
  <h2>Other links</h2>
  {#each groups.others as [group, links] (group)}
    <details class="group" open={links.length === 1}>
      <summary>{group}</summary>
      {#each links as link (link.group + (link.board ?? link.page ?? link.path ?? link.title))}
        {@const target = href(link)}
        <p class="item">{#if target}<a href={target} onclick={e => inside(e, link)}>{link.title}</a>{:else}<span class="plain">{link.title}</span>{/if}<span>{link.text}</span></p>
      {/each}
    </details>
  {/each}
  <details class="group">
    <summary>Installs and schedules</summary>
    <section aria-label="Installs and schedules">
    <section aria-label="Install timings">
    <h3>Did the last install slow the board?</h3>
    <p class="totals" class:regression={perf?.level === 'attention'}>
      {#if perf?.ratio != null && !perf.stale}
        {{ attention: 'Regression', ok: 'No regression', unknown: 'Unconfirmed' }[perf.level]} · building the board took {perf.ratio.toFixed(2)}× the time of the previous record
      {:else}
        {perf?.summary ?? 'State build unknown · no record'}
      {/if}
    </p>
    {#if perf?.history?.length}
      <table aria-label="Recent installs">
        <thead><tr><th>Install, UTC</th><th>State ms</th><th>Local</th><th>Queue</th><th>CI run</th></tr></thead>
        <tbody>
          {#each perf.history as sample}
            {@const date = new Date(sample.at * 1000).toJSON()}
            <tr>
              <th scope="row"><code title={sample.rev}>{sample.rev.slice(0, 7)}</code>{#if date}<time datetime={date} title={date}>{date.slice(5, 16).replace('T', ' ')}</time>{/if}</th>
              <td>{sample.ms.toFixed(1)}</td>
              <td>{sample.local_ms == null ? '—' : sample.local_ms < 1000 ? sample.local_ms + 'ms' : fmt(Math.round(sample.local_ms / 1000))}</td>
              <td>{sample.ci ? fmt(sample.ci.queue_seconds) : '—'}</td>
              <td>{#if sample.ci}<a href={`${GITHUB}/actions/runs/${sample.ci.run}`} aria-label={`PR #${sample.ci.pr} · run ${sample.ci.run} · ${fmt(sample.ci.run_seconds)}`}>{fmt(sample.ci.run_seconds)}</a>{:else}—{/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      <p class="muted">Newest records first. State build is flagged when alternating the previous and current executables on the same host shows the current one above 1.5× and the previous install took at least 100 ms; the ratio above compares the recorded times. Local shows the last successful verification of the same Git tree. Queue and CI run show time waiting and running. A dash means no record.</p>
    {/if}
    </section>
    <h3>Did the periodic jobs run?</h3>
    {#each data.schedules ?? [] as entry (entry.device)}
      <p class="item"><span>{entry.device}</span><span>{entry.last_result ?? 'no result'}{unfinished(entry)} · last {when(entry.last_finished_at)} UTC · due {when(entry.next_due_at)} UTC</span></p>
    {:else}
      <p class="muted">No periodic job is recorded yet.</p>
    {/each}
    {#if timings}
      <details ontoggle={e => { if (e.currentTarget.open) timings.flush(); }}>
      <summary>Display and typing time on this device</summary>
      <section aria-label="Browser timings">
        {#each ['board', 'comment'] as metric}
          {@const rows = metric === 'board' ? timings.samples.board : timings.samples.comment}
          <p class="totals"><strong>{metric === 'board' ? 'First view' : 'Comment edit'}</strong> · {rows.length} {rows.length === 1 ? 'sample' : 'samples'}
            {#if !rows.length} · Not measured yet{:else if rows.length < 5} · Small sample{/if}
            {#if rows.length}<br />{rows.slice(-4).map(row => row[1]).join(' → ')} ms{/if}
          </p>
        {/each}
        {#if timings.unsupported}<p>Frame timing unsupported</p>{/if}
        {#if timings.skipped}<p>{timings.skipped}</p>{/if}
        {#if timings.memoryOnly}<Notice id="links-storage-unavailable">Storage unavailable · this page only</Notice>{/if}
        <p class="muted">Latest four, oldest first. Up to 20 per measure over 7 days, local to this account.</p>
        <p class="muted">First view starts at navigation and can end on the compact home before the full board loads. It excludes sign-in and Back or Forward visits. Comment edits start at native input or a virtual keyboard preview or edit. Nearby edits count once. Both estimates end at the second animation frame after the change and skip hidden intervals. Actual paint may differ.</p>
      </section>
      </details>
    {/if}
    </section>
  </details>
</section>
<style>
  .links { padding-bottom: var(--g9); }
  h1 { font-size: var(--fs-title); margin: var(--g1) 0; scroll-margin-top: var(--g1); }
  h2 { font-size: var(--fs-ui); color: var(--fg-muted); margin: 0; }
  nav { margin-bottom: var(--g8); }
  .document { display: grid; grid-template-columns: fit-content(50%) minmax(0, 1fr); gap: 0 var(--g5); align-content: center; align-items: baseline; min-height: var(--tap); margin: 0; padding: var(--g1) 0; text-decoration: none; overflow-wrap: anywhere; }
  .document span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font: var(--fs-body)/1.4 var(--sans); color: var(--fg-muted); }
  .document u { text-underline-offset: .18em; }
  nav a:hover, nav summary:hover { background: var(--row); }
  nav > details { padding-left: var(--g5); }
  nav > details > summary { margin-left: calc(-1 * var(--g5)); }
  .children { margin-left: var(--g1); border-left: 1px solid var(--line-strong); padding-left: var(--g5); }
  nav > details, .group { border-bottom: 1px solid var(--line); }
  nav summary, .group > summary { font-weight: 600; line-height: var(--tap); cursor: pointer; overflow-wrap: anywhere; }
  h3 { margin: var(--g6) 0 0; font-size: var(--fs-ui); letter-spacing: .03em; }
  table { width: 100%; table-layout: fixed; border-collapse: collapse; font-size: var(--fs-ui); font-variant-numeric: tabular-nums; }
  th, td { text-align: right; overflow-wrap: anywhere; padding: var(--g1) 0; border-bottom: 1px solid var(--line); }
  th:first-child { text-align: left; }
  time { display: block; font-weight: normal; color: var(--fg-muted); }
  td a { display: inline-flex; align-items: center; justify-content: end; width: 100%; min-height: var(--tap); }
  .regression { color: var(--need); }
  .totals { overflow-wrap: anywhere; margin: var(--g1) 0; font-size: var(--fs-ui); }
  .item { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: var(--g0) var(--g6); margin: 0; padding: var(--g1) 0; overflow-wrap: anywhere; }
  .item span { color: var(--dim); font-size: var(--fs-ui); }
  .plain { font-weight: 700; color: var(--fg) !important; font-size: inherit !important; }
  @container stage (max-width: 700px) {
    .item, .document { grid-template-columns: minmax(0, 1fr); }
    .document span { display: none; }
  }
</style>
