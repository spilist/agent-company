<script lang="ts">
  import { onMount } from 'svelte';
  import Conversation from './Conversation.svelte';
  import TerminalAction from './TerminalAction.svelte';
  import InputStatus from './InputStatus.svelte';
  import WikiPanel from './WikiPanel.svelte';
  import Delivery from './Delivery.svelte';
  import TargetLinks from './TargetLinks.svelte';
  import Composer from './Composer.svelte';
  import { actorName, frameOf, fileLink, parentTitle, terminalLink, threadTitle, reviewLine, type ImageRef, type Outbox, type SavedSubmission, type Submit, type Target, type Thread, type Workspace } from './workspace.ts';
  let { data, thread, connected, pending, busy, send, disabled, outbox, upload, download, loadImage, close, open, visit, here, root, token }: { data: Workspace; thread: Thread; connected: boolean; pending: SavedSubmission | null; busy: boolean; send: Submit; disabled: boolean; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; download: (id: string, title: string) => Promise<void>; loadImage: (id: string) => Promise<string>; close: () => void; open: (id: string) => void; visit: (target: Target) => void; here: string; root: string; token: string } = $props();
  let mode = $state('conversation');
  let loaded = $state(false);
  let heading: HTMLHeadingElement;
  let pane: HTMLElement;
  const frame = $derived(frameOf(data, thread));
  const current = $derived(thread.interpretation?.current);
  const links = $derived(data.interpretations.filter(i => i.thread === thread.id || i.object === (thread.target.kind === 'main' || thread.target.kind === 'document' ? '' : thread.target.id)));
  const tasks = $derived(data.journal.tasks.filter(t => (thread.target.kind === 'task' && thread.target.id === t.id) || (thread.target.kind === 'mission' && thread.target.id === t.mission) || links.some(i => i.object === t.id)));
  const task = $derived(tasks[0]);
  const work = $derived(task ? data.goals.flatMap(g => g.work).find(w => w.task === task.id) : undefined);
  const report = $derived(task ? task.reports.find(r => r.id === task.latest_report) ?? task.reports.at(-1) : undefined);
  onMount(() => { mode = localStorage.getItem(`ac.thread.mode.${thread.id}`) ?? 'conversation'; loaded = true;
    // Opening a conversation is ready to type on a keyboard device; on a touch screen focusing the input would raise the keyboard unasked, so the title takes focus there.
    (matchMedia('(pointer: coarse)').matches ? heading : pane.querySelector<HTMLElement>('textarea[aria-label="Message"]') ?? heading)?.focus({ preventScroll: true });
  });
  $effect(() => { if (loaded) localStorage.setItem(`ac.thread.mode.${thread.id}`, mode); });
</script>
<aside class="pane" aria-label="Selected conversation" bind:this={pane!}>
  <header><p class="parent">{thread.target.kind === 'mission' ? 'GOAL' : thread.target.kind.toUpperCase()} / {parentTitle(data, thread.target)}</p><button class="close" aria-label="Close conversation" onclick={close}>×</button></header>
  <h2 bind:this={heading!} tabindex="-1">{threadTitle(data, thread)}</h2>
  <p class="owner">{thread.route_role === 'main' ? 'With main' : 'With'} · {actorName(data, thread.session)}{#if terminalLink(data, thread, here)}{' · '}<a href={terminalLink(data, thread, here)}>Open the terminal</a>{/if}</p>
  <TerminalAction {data} {thread} {here} {root} {token} {disabled} />
  <nav aria-label="Conversation views">{#each [['conversation','Conversation'],['knowledge','Knowledge']] as [key,label]}<button class:active={mode === key} aria-pressed={mode === key} onclick={() => mode = key}>{label}</button>{/each}</nav>
  <div class="pane-body">
    {#if mode === 'conversation'}
      {#if task}{#if report}<p class="review-status">{reviewLine(data, task.id, report.commit ?? null)}</p>{/if}<details class="work-line"><summary>Work · {work?.label}{#if report} · latest report{/if}</summary>{#if report}<p class="prose">{report.summary}</p>{#if report.resume_when}<p>Resume when: {report.resume_when}</p>{/if}{#each report.evidence as evidence}<p class="evidence">{evidence.observation}<br />{#if fileLink(data, evidence.reference, here)}<a href={fileLink(data, evidence.reference, here)}>{evidence.reference}</a>{:else}<code>{evidence.reference}</code>{/if}</p>{/each}{:else}<p class="muted">No report yet.</p>{/if}{#each task.assessments.slice(-1) as assessment}<p class="assessment"><strong>{assessment.consumer === 'commander' ? 'Human assessment' : 'Technical assessment'} · {actorName(data, assessment.consumer)}</strong> {assessment.verdict} · {assessment.summary}</p>{/each}</details>{/if}
      {#if thread.target.kind === 'document'}<p class="work-line">Document · {#if fileLink(data, thread.target.reference, here)}<a href={fileLink(data, thread.target.reference, here)}>{thread.target.reference}</a>{:else}<code>{thread.target.reference}</code>{/if} · version {thread.target.version}</p>{/if}
      {#if frame}<div class="interpretation" class:stale={!current}><p class="eyebrow">{current ? 'CURRENT INTERPRETATION' : 'EARLIER INTERPRETATION · NEW CONTEXT'}</p><p>{frame.summary}</p><p class="next">Next: {frame.next}</p>{#if frame.links.length}<TargetLinks {data} targets={frame.links} {visit} label="Related context" />{/if}</div>{/if}
      <InputStatus {data} {thread} {connected} {pending} {busy} />
      {#if data.delivery.attempts.some(a => a.thread === thread.id) || data.delivery.pending.some(p => p.thread === thread.id)}<details class="work-line"><summary>Delivery</summary><Delivery {data} {thread} /></details>{/if}
      <Conversation {data} {thread} {send} {disabled} {upload} {loadImage} {visit} />
    {:else if mode === 'knowledge'}<WikiPanel {data} {thread} {disabled} {download} />
    {/if}
  </div>
  <Composer context={`thread.${thread.id}`} thread={thread.id} target={thread.target} {outbox} {upload} {loadImage} label="Message" placeholder="Continue this conversation…" />
</aside>
<style>
  .work-line { margin: 0 0 10px; font-size: var(--fs-ui); }.work-line summary { cursor: pointer; font-weight: 700; }
  .pane { position: fixed; top: max(var(--workspace-top, 0px), var(--visible-top, 0px)); right: 0; bottom: var(--keyboard, 0px); width: 560px; max-width: 100vw; z-index: 20; background: var(--bg); border-left: 1px solid var(--line-strong); display: flex; flex-direction: column; color: var(--fg); }
  header { padding: 8px 12px 0; display: flex; align-items: center; justify-content: space-between; gap: var(--g5); }.parent { margin: 0; font-size: var(--fs-tag); letter-spacing: .05em; color: var(--dim); min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }.close { background: none; font-size: var(--fs-title); padding: 0 6px; }
  h2 { font-size: var(--fs-read); font-weight: 700; line-height: 1.4; margin: 2px 12px; overflow-wrap: anywhere; }.owner { margin: 0 12px 2px; color: var(--dim); font-size: var(--fs-ui); line-height: 1.3; }
  nav { display: flex; margin: 0; padding: 0; border-bottom: 1px solid var(--line); }nav button { background: none; border-radius: 0; padding: 0 14px; min-height: var(--tap); font-size: var(--fs-body); color: var(--dim); border-bottom: 2px solid transparent; }nav button.active { color: var(--fg); font-weight: 700; border-bottom-color: var(--fg); }
  .pane-body { padding: 8px 12px; overflow: auto; overscroll-behavior: contain; min-height: 30px; flex: 1; }.pane > :global(.composer) { flex-shrink: 1; min-height: 60px; padding-bottom: calc(8px + var(--sb)); }.interpretation { border-left: 3px solid var(--line-strong); padding: 6px 10px; margin-bottom: 14px; font-size: var(--fs-body); line-height: 1.5; background: var(--row); }.interpretation p { margin: 3px 0; }.interpretation.stale { border-color: var(--need); background: var(--need-bg); }.eyebrow { font-size: var(--fs-tag); letter-spacing: .05em; color: var(--dim); }.stale .eyebrow { color: var(--need); }.next { color: var(--fg-muted); }
  details { font-size: var(--fs-ui); margin: 10px 0; }summary { cursor: pointer; line-height: 1.5; }.prose { font-size: var(--fs-body); }code { font-size: var(--fs-ui); overflow-wrap: anywhere; }.assessment { padding: 8px; background: var(--row); font-size: var(--fs-ui); margin-top: 10px; }.evidence { line-height: 1.5; overflow-wrap: anywhere; }.review-status { font-size: var(--fs-ui); line-height: 1.5; overflow-wrap: anywhere; margin: 6px 0; color: var(--fg-muted); }
  @media (max-width: 650px) { .pane-body { padding: 10px 12px; }header { padding: 8px 12px 0; }h2 { margin: 4px 12px; }.owner { margin: 0 12px 6px; }nav button { padding: 0 10px; font-size: var(--fs-ui); } }
  @media (max-width: 650px), (pointer: coarse) { .close { min-width: var(--tap); min-height: var(--tap); }.owner a { display: inline-block; padding: 27px 0 2px; margin: -27px 0 -2px; } }
  @media (min-width: 1200px) { .pane { position: static; width: 520px; max-width: none; height: 100%; min-height: 0; z-index: auto; } }
</style>
