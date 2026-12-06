<script lang="ts">
  import { onMount } from 'svelte';
  import FileLink from './FileLink.svelte';
  import type { FilesClient, FileRef } from './files.ts';
  import Conversation from './Conversation.svelte';
  import InputStatus from './InputStatus.svelte';
  import WikiPanel from './WikiPanel.svelte';
  import Delivery from './Delivery.svelte';
  import TargetLinks from './TargetLinks.svelte';
  import { actorName, isFrameCurrent, latestFrame, parentTitle, phaseName, safeLink, threadTitle, type SavedSubmission, type Submit, type Target, type Thread, type Workspace } from './workspace.ts';
  let { data, thread, connected, pending, busy, send, disabled, download, loadImage, close, open, visit, files, openFile }: { data: Workspace; thread: Thread; connected: boolean; pending: SavedSubmission | null; busy: boolean; send: Submit; disabled: boolean; download: (id: string, title: string) => Promise<void>; loadImage: (id: string) => Promise<string>; close: () => void; open: (id: string) => void; visit: (target: Target) => void; files: FilesClient; openFile: (reference: FileRef) => void } = $props();
  let mode = $state('conversation');
  let loaded = $state(false);
  let heading: HTMLHeadingElement;
  const frame = $derived(latestFrame(data, thread));
  const current = $derived(frame && isFrameCurrent(data, thread, frame));
  const links = $derived(data.interpretations.filter(i => i.thread === thread.id || i.object === (thread.target.kind === 'main' || thread.target.kind === 'document' ? '' : thread.target.id)));
  const tasks = $derived(data.journal.tasks.filter(t => (thread.target.kind === 'task' && thread.target.id === t.id) || (thread.target.kind === 'mission' && thread.target.id === t.mission) || links.some(i => i.object === t.id)));
  onMount(() => { mode = localStorage.getItem(`ac.thread.mode.${thread.id}`) ?? 'conversation'; loaded = true; heading?.focus({ preventScroll: true }); });
  $effect(() => { if (loaded) localStorage.setItem(`ac.thread.mode.${thread.id}`, mode); });
</script>
<aside class="pane" aria-label="Selected conversation">
  <header><p class="parent">{thread.target.kind === 'mission' ? 'GOAL' : thread.target.kind.toUpperCase()} / {parentTitle(data, thread.target)}</p><button class="close" aria-label="Close conversation" onclick={close}>×</button></header>
  <h2 bind:this={heading!} tabindex="-1">{threadTitle(data, thread)}</h2>
  <p class="owner">{thread.route_role === 'main' ? 'With main' : 'With'} · {actorName(data, thread.session)}</p>
  <nav aria-label="Conversation views">{#each [['conversation','Conversation'],['knowledge','Knowledge'],['evidence','Work & evidence']] as [key,label]}<button class:active={mode === key} aria-pressed={mode === key} onclick={() => mode = key}>{label}</button>{/each}</nav>
  <div class="pane-body">
    {#if mode === 'conversation'}
      {#if frame}<div class="interpretation" class:stale={!current}><p class="eyebrow">{current ? 'CURRENT INTERPRETATION' : 'EARLIER INTERPRETATION · NEW CONTEXT'}</p><p>{frame.summary}</p><p class="next">Next: {frame.next}</p>{#if frame.links.length}<TargetLinks {data} targets={frame.links} {visit} label="Related context" />{/if}</div>{/if}
      <InputStatus {data} {thread} {connected} {pending} {busy} evidence={() => mode = 'evidence'} />
      <Conversation {data} {thread} {send} {disabled} {loadImage} {visit} />
    {:else if mode === 'knowledge'}<WikiPanel {data} {thread} {disabled} {download} />
    {:else}
      {#if thread.target.kind === 'document'}<section><h3>Document context</h3><p>{#if safeLink(thread.target.reference)}<a href={safeLink(thread.target.reference)} target="_blank" rel="noreferrer">{thread.target.reference}</a>{:else}<code>{thread.target.reference}</code>{/if}<FileLink reference={thread.target.reference} {files} open={openFile} /></p><p class="muted">Observed version: {thread.target.version}</p>{#if thread.target.anchor}<blockquote class="prose">{thread.target.anchor}</blockquote>{/if}</section>{/if}
      {#if links.length}<section><h3>From this conversation</h3>{#each links as link}<p class="linked"><span>{link.kind === 'mission' ? 'Goal interpretation' : 'Related work'} · {actorName(data, link.actor)}</span>{#if data.threads.some(t => t.id === link.object)}<button onclick={() => open(link.object)}>Open work ↗</button>{/if}</p>{#if link.reason}<p class="muted">{link.reason}</p>{/if}<details><summary>Original source and considered context</summary><code>{link.source?.event ?? link.basis.coverage.last_message}</code><p class="muted">{link.basis.coverage.count} messages considered. Original message identity is unchanged.</p></details>{/each}</section>{/if}
      {#each tasks as task (task.id)}<section class="task"><p class="eyebrow">{phaseName[task.state.phase]}</p><h3>{task.revisions.at(-1)?.title}</h3><p class="prose">{task.revisions.at(-1)?.requirements}</p>{#each task.reports as report}<details open={report.id === task.latest_report}><summary>{report.outcome === 'delivered' ? 'Reported result' : report.outcome === 'uncertain' ? 'Uncertain effect' : 'Waiting'} · {actorName(data, report.actor)}</summary><p class="prose">{report.summary}</p>{#if report.resume_when}<p>Resume when: {report.resume_when}</p>{/if}{#each report.evidence as evidence}<p class="evidence">{evidence.observation}<br />{#if safeLink(evidence.reference)}<a href={safeLink(evidence.reference)} target="_blank" rel="noreferrer">{evidence.reference}</a>{:else}<code>{evidence.reference}</code>{/if}<FileLink reference={evidence.reference} {files} open={openFile} /></p>{/each}</details>{/each}{#each task.assessments as assessment}<div class="assessment"><strong>{assessment.consumer === 'commander' ? 'Human assessment' : 'Technical assessment'} · {actorName(data, assessment.consumer)}</strong><p>{assessment.verdict} · {assessment.summary}</p></div>{/each}</section>{/each}
      {#if !tasks.length && !links.length}<p class="muted">A conversation does not need to become a task. Agent interpretations and related work appear here when useful.</p>{/if}
      {#if frame}<details><summary>Interpretation history</summary>{#each data.frames.filter(f => f.thread === thread.id) as old}<h4>{old.title}</h4><p class="prose">{old.summary}</p><p class="muted">{old.basis.coverage.count} messages considered · {new Date(old.recorded_at).toLocaleString()}</p>{#each old.evidence as e}<p>{e.observation}<br /><code>{e.reference}</code><FileLink reference={e.reference} {files} open={openFile} /></p>{/each}{/each}</details>{/if}
      <Delivery {data} {thread} />
    {/if}
  </div>
</aside>
<style>
  .pane { position: fixed; top: 76px; right: 18px; bottom: 143px; width: 530px; max-width: calc(100vw - 36px); z-index: 20; background: #fffef9; border: 1px solid #d1d8c9; border-radius: 12px; box-shadow: -12px 12px 50px #3d483321; display: flex; flex-direction: column; color: #3c4935; }
  header { padding: 18px 24px 0; display: flex; align-items: center; justify-content: space-between; gap: 12px; }.parent { font-size: 9px; letter-spacing: .09em; color: #8a917f; max-width: 88%; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }.close { border: 0; background: none; font-size: 23px; padding: 0 7px; }
  h2 { font: 24px/1.4 Georgia, serif; margin: 10px 24px 8px; overflow-wrap: anywhere; }.owner { margin: 0 24px 18px; color: #89917f; font-size: 10px; }
  nav { display: flex; gap: 20px; margin: 0 24px; border-bottom: 1px solid #dde2d4; }nav button { border: 0; background: none; border-radius: 0; padding: 12px 0; font-size: 11px; color: #929787; border-bottom: 2px solid transparent; }nav button.active { color: #426344; border-bottom-color: #426344; }
  .pane-body { padding: 22px 24px; overflow: auto; overscroll-behavior: contain; min-height: 0; }.interpretation { background: #edf1e4; border-left: 2px solid #9eb18c; padding: 14px 16px; margin-bottom: 24px; font-size: 12px; line-height: 1.65; }.interpretation p { margin: 5px 0; }.interpretation.stale { background: #f8f0de; border-color: #c4a15f; }.eyebrow { font-size: 9px; letter-spacing: .08em; color: #849273; }.next { color: #798268; }
  section { margin-bottom: 24px; }h3 { font-size: 14px; }h4 { font-size: 12px; }.task { border-bottom: 1px solid #dfe3d6; padding-bottom: 20px; }details { font-size: 11px; margin: 16px 0; }summary { cursor: pointer; line-height: 1.6; }.prose { font-size: 12px; }code { font-size: 10px; overflow-wrap: anywhere; }.linked { display: flex; gap: 10px; align-items: center; justify-content: space-between; font-size: 12px; }.linked button { font-size: 10px; }.assessment { padding: 14px; background: #edf2e7; font-size: 11px; margin-top: 14px; }.evidence { line-height: 1.6; overflow-wrap: anywhere; }
  @media (max-width: 650px) { .pane { top: 58px; bottom: 164px; right: 8px; max-width: calc(100vw - 16px); }.pane-body { padding: 16px; }header { padding: 10px 16px 0; }h2 { font-size: 21px; margin: 4px 16px 8px; }.owner { margin: 0 16px 8px; }nav { margin: 0 16px; gap: 16px; }nav button { font-size: 10px; } }
</style>
