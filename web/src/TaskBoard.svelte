<script lang="ts">
  import WikiPanel from './WikiPanel.svelte';
  import { onMount } from 'svelte';
  import type { Task, Basis, Report } from './journal.ts';
  import { basis, phaseName, safeLink, type Workspace, type Submit } from './workspace.ts';

  let { data, task, send, download, disabled }: { data: Workspace; task: Task; send: Submit; download: (id: string, title: string) => Promise<void>; disabled: boolean } = $props();
  let comment = $state('');
  let assessment = $state('');
  let review = $state<{ report: Report; expected: Basis } | null>(null);
  let edit = $state<{ expected: Basis; title: string; requirements: string; reason: string } | null>(null);
  let targetSession = $state('');
  let assignmentReason = $state('');
  let cancelReason = $state('');
  let loaded = $state(false);
  const current = $derived(task.revisions.at(-1)!);
  const thread = $derived(data.threads.find(t => t.task === task.id)!);
  const member = $derived(data.sessions.find(s => s.id === thread.session)!);
  const original = $derived(data.journal.missions.find(m => m.id === task.mission)!.revisions[0]);
  const comments = $derived(data.comments.filter(c => c.task === task.id));
  const report = $derived(task.reports.find(r => r.id === task.latest_report));
  const staleReview = $derived(!!review && (task.latest_report !== review.report.id || JSON.stringify(basis(task)) !== JSON.stringify(review.expected) || task.state.phase !== 'reported'));

  onMount(() => {
    try {
      const saved = JSON.parse(localStorage.getItem(`ac.workspace.task.${task.id}`) ?? '{}');
      comment = saved.comment ?? ''; assessment = saved.assessment ?? ''; review = saved.review ?? null; edit = saved.edit ?? null;
    } catch { /* @recovery A damaged browser draft does not change the authoritative workspace. */ }
    loaded = true;
  });
  $effect(() => {
    if (loaded) localStorage.setItem(`ac.workspace.task.${task.id}`, JSON.stringify({ comment, assessment, review, edit }));
  });

  async function postComment() {
    if (await send({ operation: 'comment', task: task.id, body: comment })) comment = '';
  }
  async function assess(verdict: 'accept' | 'reject') {
    if (!review) return;
    if (await send({ operation: 'assess', task: task.id, expected: review.expected, report: review.report.id, verdict,
      summary: assessment, evidence: [{ reference: `workspace:${task.id}/${review.report.id}`, observation: assessment }] })) {
      assessment = ''; review = null;
    }
  }
</script>

<article class="panel detail" aria-label="Selected request">
  <div class="status-row"><span class="status" class:attention={task.state.phase === 'reported'}>{phaseName[task.state.phase]}</span><span class="muted">Revision {current.revision}</span></div>
  <h2>{current.title}</h2>
  <div class="assignment"><span>Assigned to <strong>{member.label}</strong></span><span>{member.engine} · {task.current_sortie ? 'Pickup recorded' : 'No active sortie'}</span></div>
  <section aria-label="Acceptance criteria"><h3>Acceptance criteria</h3><p class="prose">{current.requirements}</p></section>
  <details class="original"><summary>Original request & provenance</summary><div class="prose">{original.original.content.map(c => c.text ?? '').join('\n')}</div><p class="muted">Recorded {original.recorded_at} · {original.original.origin ?? 'preserved source'}</p><code>{original.source.snapshot}</code></details>

  {#if report}
    <section class="report" aria-label="Current report">
      <div class="section-heading"><h3>{report.outcome === 'delivered' ? 'Report for your review' : report.outcome === 'uncertain' ? 'Outcome uncertain' : 'Waiting on a condition'}</h3><span class="muted">{report.actor}</span></div>
      <p class="prose">{report.summary}</p>
      {#if report.resume_when}<p><strong>Resume when:</strong> {report.resume_when}</p>{/if}
      {#each report.evidence as evidence}<div class="evidence"><p class="prose">{evidence.observation}</p>{#if safeLink(evidence.reference)}<a href={safeLink(evidence.reference)} target="_blank" rel="noreferrer">{evidence.reference}</a>{:else}<code>{evidence.reference}</code>{/if}</div>{/each}
      {#if task.state.phase === 'reported' && !review}<button class="primary" disabled={disabled} onclick={() => { review = { report: structuredClone($state.snapshot(report)), expected: basis(task) }; }}>Review this report</button>{/if}
    </section>
  {/if}
  {#if review}
    <section class="review-form" aria-label="Consumer assessment">
      <h3>Your assessment</h3>
      <p class="muted">Reviewing report {review.report.id} against revision {review.expected.revision}.</p>
      <blockquote class="prose">{review.report.summary}</blockquote>
      {#if staleReview}<p role="alert">The task or report changed. This review cannot be submitted. Read the current report and start a new review.</p>{/if}
      <label>What did you verify?<textarea bind:value={assessment} rows="3" placeholder="Record the result you observed." maxlength="65536"></textarea></label>
      <div class="actions"><button class="primary" disabled={disabled || staleReview || !assessment.trim()} onclick={() => void assess('accept')}>Accept result</button><button disabled={disabled || staleReview || !assessment.trim()} onclick={() => void assess('reject')}>Request changes</button><button onclick={() => review = null}>Close review</button></div>
    </section>
  {/if}
  {#if task.state.phase === 'accepted'}
    {@const accepted = task.assessments.at(-1)!}
    <section class="accepted"><h3>Accepted by {accepted.consumer}</h3><p class="prose">{accepted.summary}</p><span class="muted">{accepted.recorded_at}</span></section>
  {/if}

  <WikiPanel {data} {task} {send} {download} {disabled} />

  <section class="conversation" aria-label="Conversation">
    <h3>Conversation <span class="muted">{comments.length}</span></h3>
    {#each comments as message (message.id)}
      <div class="message"><div class="message-meta"><strong>{message.actor === 'commander' ? 'Commander' : data.sessions.find(s => s.id === message.actor)?.label ?? message.actor}</strong><time datetime={message.recorded_at}>{new Date(message.recorded_at).toLocaleString()}</time></div><p class="prose">{message.body}</p>{#if message.actor === 'commander'}<span class="muted">{message.acknowledged_by.includes(thread.session) ? 'Acknowledged by assigned session' : 'Awaiting session acknowledgement'}</span>{/if}</div>
    {/each}
    <form onsubmit={event => { event.preventDefault(); void postComment(); }}><label>Add a comment<textarea bind:value={comment} rows="3" required maxlength="65536" placeholder="Clarify, ask a question, or share an observation."></textarea></label><div><button disabled={disabled}>Post comment</button></div></form>
  </section>

  <details class="history"><summary>Work & assessment history</summary>
    {#each task.sorties as sortie}<p class="muted">Pickup · {sortie.owner} · revision {sortie.basis.revision} · {sortie.recorded_at}</p>{/each}
    {#each task.reports as entry}<section><h3>{entry.outcome} · revision {entry.basis.revision}</h3><p class="prose">{entry.summary}</p><span class="muted">{entry.actor} · {entry.recorded_at}</span></section>{/each}
    {#each task.assessments as entry}<section><h3>{entry.verdict} · revision {entry.basis.revision}</h3><p class="prose">{entry.summary}</p><span class="muted">{entry.consumer} · {entry.recorded_at}</span></section>{/each}
    {#each task.revisions as revision}<section><h3>Requirements · revision {revision.revision}</h3><p class="prose">{revision.requirements}</p><span class="muted">{revision.reason}</span></section>{/each}
  </details>
  <details class="management"><summary>Change requirements or assignment</summary>
    <p class="muted">A requirement change or reassignment reopens work and releases the current sortie. Earlier reports and assessments remain in history.</p>
    {#if edit}
      <form onsubmit={event => { event.preventDefault(); if (edit) void send({ operation: 'revise', task: task.id, ...edit }).then(ok => { if (ok) edit = null; }); }}>
        <label>Revised title<input bind:value={edit.title} required maxlength="200" /></label>
        <label>Revised acceptance criteria<textarea bind:value={edit.requirements} rows="3" required maxlength="65536"></textarea></label>
        <label>Reason for revision<input bind:value={edit.reason} required maxlength="2000" /></label>
        <div class="actions"><button disabled={disabled}>Save requirements</button><button type="button" onclick={() => edit = null}>Discard revision draft</button></div>
      </form>
    {:else}<button disabled={disabled} onclick={() => edit = { expected: basis(task), title: current.title, requirements: current.requirements, reason: '' }}>Revise requirements</button>{/if}
    <form class="reassign" onsubmit={event => { event.preventDefault(); void send({ operation: 'assign', task: task.id, expected: basis(task), session: targetSession, reason: assignmentReason }); }}>
      <label>Reassign to<select bind:value={targetSession} required><option value="" disabled>Select a session</option>{#each data.sessions as choice}<option value={choice.id}>{choice.label}</option>{/each}</select></label>
      <label>Reason for reassignment<input bind:value={assignmentReason} required maxlength="2000" /></label><div><button disabled={disabled}>Reassign and reopen</button></div>
    </form>
    {#if !['accepted', 'cancelled'].includes(task.state.phase)}<form class="reassign" onsubmit={event => { event.preventDefault(); void send({ operation: 'cancel', task: task.id, expected: basis(task), reason: cancelReason }); }}><label>Reason for cancellation<input bind:value={cancelReason} required maxlength="2000" /></label><div><button disabled={disabled}>Cancel work</button></div></form>{/if}
    <p class="muted">Session identity: <code>{member.provider_session}</code></p>
  </details>
</article>

<style>
  h2 { font-family: ui-serif, Georgia, serif; font-size: 1.8rem; font-weight: 500; line-height: 1.25; margin: 20px 0 16px; overflow-wrap: anywhere; }
  .status-row, .section-heading { display: flex; align-items: center; justify-content: space-between; gap: 14px; flex-wrap: wrap; }
  .status { font-size: .7rem; font-weight: 650; padding: 5px 9px; border: 1px solid #cbd6c8; border-radius: 4px; background: #edf2e9; }
  .status.attention { color: #8b631b; background: #f8efd9; border-color: #e8d7ad; }
  .assignment { display: flex; flex-wrap: wrap; gap: 8px 16px; font-size: .78rem; color: #6c7b70; margin-bottom: 25px; }
  .prose { font-size: .9rem; }
  details { border-top: 1px solid #dce2d8; margin-top: 24px; padding-top: 16px; }
  summary { font-size: .83rem; font-weight: 600; cursor: pointer; padding: 5px 0; }
  details > div, details > p { margin-top: 15px; }
  code { overflow-wrap: anywhere; font-size: .72rem; color: #6d7a70; }
  .report, .review-form, .accepted { margin-top: 27px; padding: 20px; border-radius: 7px; background: #f0f3eb; border: 1px solid #d8e1cf; }
  .report h3, .review-form h3, .accepted h3 { margin-top: 0; }
  .section-heading h3 { margin-bottom: 0; }
  .evidence { border-top: 1px solid #d5dfcf; padding: 10px 0; }
  .evidence a { display: block; font-size: .78rem; overflow-wrap: anywhere; }
  .report > button { margin-top: 16px; }
  .review-form { background: #fcf4e3; border-color: #e7d7b5; }
  blockquote { margin: 14px 0; border-left: 3px solid #d7bb7c; padding-left: 15px; }
  .actions { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 16px; }
  .conversation { margin-top: 32px; }
  .message { padding: 18px 0; border-top: 1px solid #e2e5dc; }
  .message-meta { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 8px; font-size: .76rem; }
  .message-meta time { color: #7b877b; font-size: .7rem; }
  .message p { margin: 9px 0; }
  .conversation form { padding-top: 20px; }
  .history section { border-top: 1px solid #e2e5dc; margin: 20px 0; }
  .reassign { margin-top: 26px; padding-top: 24px; border-top: 1px solid #e2e5dc; }
  .management form { margin-top: 20px; }
  @media(max-width: 760px) { .report, .review-form, .accepted { padding: 16px; } }
</style>
