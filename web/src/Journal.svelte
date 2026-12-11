<script lang="ts">
  import type { Journal, Phase, Evidence, Original } from './journal.ts';
  let { data }: { data: Journal } = $props();
  const priority: Record<Phase, number> = { reported: 0, waiting: 1, running: 2, ready: 3, accepted: 4, cancelled: 5 };
  const tasks = $derived([...data.tasks].sort((a, b) => priority[a.state.phase] - priority[b.state.phase] || a.id.localeCompare(b.id)));
  const counts = $derived({ active: tasks.filter(t => ['ready', 'running', 'waiting'].includes(t.state.phase)).length,
    review: tasks.filter(t => t.state.phase === 'reported').length, complete: tasks.filter(t => t.state.phase === 'accepted').length });
</script>

<svelte:head><title>Operations journal · agent-company</title></svelte:head>
<a class="skip" href="#work">Skip to current work</a>
<header><span class="brand">ac <span>/ agent-company</span></span><span class="edition">Operations journal</span></header>
<main>
  <div class="intro">
    <p class="eyebrow">Intent → work → evidence → acceptance</p>
    <h1>Operations journal<span>.</span></h1>
    <p>Shared intent, current ownership and the evidence behind each outcome.</p>
    <p class="snapshot">Snapshot observed <time>{data.observed_at}</time>. Regenerate to see later changes.</p>
  </div>
  <nav class="counts" aria-label="Journal overview">
    <a href="#work"><strong>{counts.active}</strong><span>Active tasks</span></a>
    <a href="#work"><strong>{counts.review}</strong><span>Awaiting assessment</span></a>
    <a href="#work"><strong>{counts.complete}</strong><span>Complete</span></a>
    <a href="#intent"><strong>{data.missions.length}</strong><span>Missions</span></a>
  </nav>
  <section id="work" aria-labelledby="work-heading">
    <div class="section-heading"><span class="eyebrow">01 / Current work</span><h2 id="work-heading">What needs attention</h2><p>Assessments and waiting conditions appear first.</p></div>
    {#if tasks.length === 0}<p class="empty">No tasks recorded yet.</p>{/if}
    <div class="tasks">
      {#each tasks as task}
        {@const revision = task.revisions.at(-1)!}
        {@const sortie = task.sorties.find(s => s.id === task.current_sortie)}
        {@const report = task.reports.find(r => r.id === task.latest_report)}
        {@const assessment = task.state.phase === 'accepted' ? task.assessments.at(-1) : undefined}
        <article class="task" id={'task-' + task.id} data-phase={task.state.phase}>
          <div class="task-top"><span class={'status ' + task.state.phase}>{task.state.phase}</span><a href={'#mission-' + task.mission}>Mission ↗</a></div>
          <h3>{revision.title}</h3>
          <p class="requirements">{revision.requirements}</p>
          <dl class="facts"><div><dt>Owner</dt><dd>{sortie?.owner ?? 'Unassigned'}</dd></div><div><dt>Consumer</dt><dd>{revision.consumer}</dd></div><div><dt>Basis</dt><dd>Mission {revision.mission_revision} · Task {revision.revision} · Sortie {task.state.generation}</dd></div></dl>
          {#if report}
            <div class="report"><span class="eyebrow">{report.outcome === 'uncertain' ? 'Uncertain outcome' : report.outcome === 'waiting' ? 'Waiting condition' : 'Latest report'}</span><p>{report.summary}</p>
              {#if report.gate}<p class="gate" class:fail={report.gate.status === 'fail'}>gate: {report.gate.status} — {report.gate.observation}</p>{/if}
              {#if report.resume_when}<p><strong>Resume when.</strong> {report.resume_when}</p>{/if}
              {@render evidence(report.evidence)}
            </div>
          {/if}
          {#if assessment}<div class="assessment"><span class="eyebrow">Accepted by {assessment.consumer}</span><p>{assessment.summary}</p>{@render evidence(assessment.evidence)}</div>{/if}
          {#if task.state.phase === 'reported'}<p class="next">Next: {revision.consumer} assesses the delivered report against this task revision.</p>{/if}
          <details class="history"><summary>Original requirements, sorties and assessments</summary>
            <p><strong>Task.</strong> <code>{task.id}</code></p>
            {#if task.reference}<p><strong>Work reference.</strong> <code>{task.reference}</code></p>{/if}
            <p><strong>Consumer authority.</strong> {revision.authority}</p>
            <h4>Requirement history</h4>
            {#each task.revisions as prior}<div class="record"><strong>Task {prior.revision} · Mission {prior.mission_revision}</strong><p>{prior.title}</p><p>{prior.requirements}</p><p class="muted">{prior.reason} · {prior.actor} · {prior.recorded_at}</p><p>Consumer: {prior.consumer}. {prior.authority}</p></div>{/each}
            <h4>Sorties</h4>
            {#each task.sorties as prior}<p><code>{prior.id}</code> · {prior.owner} · Task {prior.basis.revision} · Generation {prior.basis.generation}</p>{/each}
            <h4>Reports</h4>
            {#each task.reports as prior}<div class="record"><strong>{prior.outcome} · {prior.actor}</strong><p>{prior.summary}</p>{#if prior.gate}<p class="gate" class:fail={prior.gate.status === 'fail'}>gate: {prior.gate.status} — {prior.gate.observation}</p>{/if}<p class="muted">Task {prior.basis.revision} · Mission {prior.basis.mission_revision} · Sortie {prior.basis.generation} · {prior.recorded_at}</p>{#if prior.resume_when}<p>Resume when: {prior.resume_when}</p>{/if}{@render evidence(prior.evidence)}</div>{/each}
            <h4>Consumer assessments</h4>
            {#if task.assessments.length === 0}<p>No assessment recorded.</p>{/if}
            {#each task.assessments as prior}<div class="record"><strong>{prior.verdict} · {prior.consumer}</strong><p>{prior.summary}</p><p class="muted">Task {prior.basis.revision} · Mission {prior.basis.mission_revision} · Sortie {prior.basis.generation} · Report <code>{prior.report}</code></p>{@render evidence(prior.evidence)}</div>{/each}
          </details>
        </article>
      {/each}
    </div>
  </section>
  <section id="intent" aria-labelledby="intent-heading">
    <div class="section-heading"><span class="eyebrow">02 / Preserved intent</span><h2 id="intent-heading">Where the work began</h2><p>Interpretation and the cited source remain distinct. For delegated work, the cited source may establish authority rather than contain the request.</p></div>
    {#each data.missions as mission}
      {@const current = mission.revisions.at(-1)!}
      <article class="mission" id={'mission-' + mission.id}><span class="eyebrow">Mission {current.revision}</span><h3>{current.title}</h3><p>{current.intent}</p>
        <details><summary>Read cited sources and prior intent</summary>
          {#each mission.revisions as prior}<div class="record"><h4>Revision {prior.revision}: {prior.title}</h4><p>{prior.intent}</p><p class="muted">Adopted by {prior.actor} · {prior.recorded_at}</p>
            {#each prior.before as original}{@render message(original, false)}{/each}
            {@render message(prior.original, true)}
            {#each prior.after as original}{@render message(original, false)}{/each}
            <details><summary>Source identity and original record</summary><dl><dt>Session</dt><dd><code>{prior.source.session}</code></dd><dt>Event</dt><dd><code>{prior.source.event}</code></dd><dt>Snapshot SHA-256</dt><dd><code>{prior.source.snapshot}</code></dd></dl><pre>{JSON.stringify(prior.original.record, null, 2)}</pre></details>
          </div>{/each}
        </details>
      </article>
    {/each}
  </section>
  <section aria-labelledby="history-heading"><div class="section-heading"><span class="eyebrow">03 / Audit</span><h2 id="history-heading">The durable record</h2></div><details><summary>Read {data.entries.length} committed journal entries</summary>
    {#each data.entries as entry}<details class="entry"><summary>{entry.sequence}. {entry.request.command.operation} · {entry.request.actor} · <code>{entry.request.key}</code></summary><pre>{JSON.stringify(entry, null, 2)}</pre></details>{/each}
  </details></section>
  <footer><span>agent-company / Operations journal</span><details><summary>Snapshot source</summary><p>{data.store}</p><p>{data.observed_at}</p><code>{data.schema}</code></details></footer>
</main>

{#snippet message(original: Original, selected: boolean)}
  <div class:request={selected} class="original"><span class="eyebrow">{selected ? 'Cited source' : original.role + ' · context'}</span><blockquote>{#each original.content as part}{#if part.text}<p>{part.text}</p>{/if}{/each}</blockquote></div>
{/snippet}

{#snippet evidence(items: Evidence[])}
  {#if items.length > 0}<ul class="evidence">{#each items as item}<li><p>{item.observation}</p><code>{item.reference}</code></li>{/each}</ul>{/if}
{/snippet}

<style>
  :global(*) { box-sizing:border-box }
  :global(html) { scroll-padding-top:24px }
  :global(body) { margin:0;background:var(--bg);color:var(--fg);font-family:var(--sans);font-size:var(--fs-read);line-height:1.65 }
  :global(a) { color:inherit;text-underline-offset:4px }
  :global(a:focus-visible),:global(summary:focus-visible) { outline:3px solid var(--fg);outline-offset:5px }
  :global(p) { margin:0 0 12px;overflow-wrap:anywhere }
  :global(h1),:global(h2),:global(h3),:global(h4) { line-height:1.2;font-weight:500 }
  :global(h2) { font-size:30px;margin:12px 0 }
  :global(h3) { font-size:24px;margin:18px 0 14px }
  :global(h4) { font-size:16px;margin:24px 0 12px }
  :global(code) { font-size:var(--fs-meta);overflow-wrap:anywhere;white-space:pre-wrap }
  :global(summary) { cursor:pointer;overflow-wrap:anywhere }
  :global(pre) { white-space:pre-wrap;overflow-wrap:anywhere;font-size:var(--fs-meta);background:var(--row);padding:16px }
  .skip { position:absolute;top:-80px;left:20px;padding:12px;background:var(--surface) }
  .skip:focus { top:12px }
  header { display:flex;justify-content:space-between;align-items:center;padding:24px 5vw;border-bottom:1px solid var(--line);gap:16px }
  .brand { font-size:22px;font-weight:650;letter-spacing:-.03em }
  .brand span { font-size:var(--fs-body);font-weight:400;letter-spacing:0;margin-left:8px }
  .edition,.eyebrow { font-size:var(--fs-meta);letter-spacing:.12em;text-transform:uppercase;color:var(--dim) }
  .edition { border:1px solid var(--line-strong);border-radius:30px;padding:5px 12px }
  main { max-width:1280px;margin:auto;padding:0 5vw }
  .intro { padding:32px 0 24px }
  h1 { font-family:var(--mono);font-size:clamp(36px,5vw,56px);letter-spacing:-.055em;margin:12px 0 18px }
  h1 span { color:var(--dim) }
  .intro>p:not(.eyebrow) { max-width:750px;color:var(--fg-muted) }
  .snapshot { font-size:var(--fs-meta) }
  .counts { display:grid;grid-template-columns:repeat(4,1fr);gap:1px;border:1px solid var(--line);background:var(--line);margin-bottom:40px }
  .counts a { text-decoration:none;background:var(--row);padding:20px 24px;display:flex;flex-direction:column }
  .counts strong { font-size:32px;font-weight:500;font-variant-numeric:tabular-nums }
  .counts span { font-size:var(--fs-ui);color:var(--dim) }
  section { padding:36px 0 44px;border-top:1px solid var(--line) }
  .section-heading { margin-bottom:28px }
  .section-heading p,.muted { color:var(--dim);font-size:var(--fs-ui) }
  .tasks { display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:20px;align-items:start }
  .task,.mission { border:1px solid var(--line);background:var(--row);border-radius:var(--r-l);padding:26px;min-width:0;overflow-wrap:anywhere }
  .task-top { display:flex;justify-content:space-between;gap:16px;align-items:center;font-size:var(--fs-meta) }
  .status { padding:3px 10px;border-radius:30px;border:1px solid var(--line-strong);background:var(--surface) }
  .status.reported,.status.waiting { border-color:var(--need);background:var(--need-bg);color:var(--need) }
  .status.accepted { background:var(--row);border-color:var(--fg-muted);color:var(--fg) }
  .status.cancelled { color:var(--dim);background:var(--row) }
  .requirements { font-size:14px;color:var(--fg-muted);white-space:pre-wrap }
  .facts { display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:12px;margin:24px 0 }
  .facts>div:last-child { grid-column:1/-1 }
  dt { font-size:var(--fs-tag);text-transform:uppercase;letter-spacing:.1em;color:var(--dim) }
  dd { margin:3px 0 12px;font-size:var(--fs-ui);overflow-wrap:anywhere }
  .report,.assessment { border-top:1px solid var(--line);padding-top:18px;margin-top:18px;font-size:var(--fs-body) }
  .report>.eyebrow,.assessment>.eyebrow { display:block;margin-bottom:12px }
  .assessment { border-color:var(--fg-muted) }
  .evidence { padding:0 0 0 18px;font-size:var(--fs-ui) }
  .evidence li { margin:12px 0 }
  .evidence p { margin:0 0 4px }
  .evidence code { color:var(--dim) }
  .next { margin:20px 0 0;padding:12px;background:var(--need-bg);font-size:var(--fs-ui) }
  .history { border-top:1px solid var(--line);padding-top:18px;margin-top:22px;font-size:var(--fs-ui) }
  .history>summary { margin-bottom:12px }
  .record { padding:18px 0;border-bottom:1px solid var(--line) }
  .gate { font-size:var(--fs-ui) }
  .gate.fail { color:var(--need);font-weight:700 }
  .mission { margin-bottom:18px }
  .mission details { font-size:var(--fs-body);margin-top:18px }
  blockquote { margin:20px 0;padding:16px 20px;border-left:3px solid var(--line-strong);background:var(--row);white-space:pre-wrap;font-size:14px }
  .original:not(.request) blockquote { font-size:var(--fs-ui);color:var(--fg-muted) }
  .entry { padding:16px 0;border-bottom:1px solid var(--line);font-size:var(--fs-ui) }
  .empty { padding:30px;border:1px dashed var(--line-strong) }
  footer { display:flex;justify-content:space-between;gap:20px;padding:28px 0 44px;border-top:1px solid var(--line);font-size:var(--fs-meta);color:var(--dim) }
  footer details { max-width:60%;overflow-wrap:anywhere }
  @media(max-width:720px) { .tasks { grid-template-columns:1fr }.counts { grid-template-columns:repeat(2,1fr) }.intro { padding-top:40px } }
  @media(max-width:440px) { header { padding:18px 6vw }.edition { font-size:9px }.brand span { font-size:var(--fs-tag) }main { padding:0 6vw }.task,.mission { padding:20px }.counts a { padding:16px }footer { flex-wrap:wrap }footer details { max-width:100% } }
</style>
