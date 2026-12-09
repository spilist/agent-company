<script lang="ts">
  import { onMount } from 'svelte';
  import Conversation from './Conversation.svelte';
  import InputStatus from './InputStatus.svelte';
  import WikiPanel from './WikiPanel.svelte';
  import Delivery from './Delivery.svelte';
  import TargetLinks from './TargetLinks.svelte';
  import Composer from './Composer.svelte';
  import { actorName, frameOf, fileLink, parentTitle, terminalLink, threadTitle, type ImageRef, type Outbox, type SavedSubmission, type Submit, type Target, type Thread, type Workspace } from './workspace.ts';
  let { data, thread, connected, pending, busy, send, disabled, outbox, upload, download, loadImage, close, open, visit, here }: { data: Workspace; thread: Thread; connected: boolean; pending: SavedSubmission | null; busy: boolean; send: Submit; disabled: boolean; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; download: (id: string, title: string) => Promise<void>; loadImage: (id: string) => Promise<string>; close: () => void; open: (id: string) => void; visit: (target: Target) => void; here: string } = $props();
  let mode = $state('conversation');
  let loaded = $state(false);
  let heading: HTMLHeadingElement;
  let pane: HTMLElement;
  const frame = $derived(frameOf(data, thread));
  const current = $derived(thread.interpretation?.current);
  const links = $derived(data.interpretations.filter(i => i.thread === thread.id || i.object === (thread.target.kind === 'main' || thread.target.kind === 'document' ? '' : thread.target.id)));
  const tasks = $derived(data.journal.tasks.filter(t => (thread.target.kind === 'task' && thread.target.id === t.id) || (thread.target.kind === 'mission' && thread.target.id === t.mission) || links.some(i => i.object === t.id)));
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
  <nav aria-label="Conversation views">{#each [['conversation','Conversation'],['knowledge','Knowledge'],['evidence','Work & evidence']] as [key,label]}<button class:active={mode === key} aria-pressed={mode === key} onclick={() => mode = key}>{label}</button>{/each}</nav>
  <div class="pane-body">
    {#if mode === 'conversation'}
      {#if frame}<div class="interpretation" class:stale={!current}><p class="eyebrow">{current ? 'CURRENT INTERPRETATION' : 'EARLIER INTERPRETATION · NEW CONTEXT'}</p><p>{frame.summary}</p><p class="next">Next: {frame.next}</p>{#if frame.links.length}<TargetLinks {data} targets={frame.links} {visit} label="Related context" />{/if}</div>{/if}
      <InputStatus {data} {thread} {connected} {pending} {busy} />
      <Conversation {data} {thread} {send} {disabled} {loadImage} {visit} />
    {:else if mode === 'knowledge'}<WikiPanel {data} {thread} {disabled} {download} />
    {:else}
      {#if thread.target.kind === 'document'}<section><h3>Document context</h3><p>{#if fileLink(data, thread.target.reference, here)}<a href={fileLink(data, thread.target.reference, here)}>{thread.target.reference}</a>{:else}<code>{thread.target.reference}</code>{/if}</p><p class="muted">Observed version: {thread.target.version}</p>{#if thread.target.anchor}<blockquote class="prose">{thread.target.anchor}</blockquote>{/if}</section>{/if}
      {#if links.length}<section><h3>From this conversation</h3>{#each links as link}<p class="linked"><span>{link.kind === 'mission' ? 'Goal interpretation' : 'Related work'} · {actorName(data, link.actor)}</span>{#if data.threads.some(t => t.id === link.object)}<button onclick={() => open(link.object)}>Open work ↗</button>{/if}</p>{#if link.reason}<p class="muted">{link.reason}</p>{/if}{#if data.journal.missions.some(m => m.id === link.object && m.revisions.at(-1)?.amended)}<p class="muted">Its source message was edited after this goal was read from it.</p>{/if}<details><summary>Original source and considered context</summary><code>{link.source?.event ?? link.basis.coverage.last_message}</code><p class="muted">{link.basis.coverage.count} messages considered. Original message identity is unchanged.</p></details>{/each}</section>{/if}
      {#each tasks as task (task.id)}<section class="task"><p class="eyebrow">{data.goals.flatMap(g => g.work).find(w => w.task === task.id)?.label}</p><h3>{task.revisions.at(-1)?.title}</h3><p class="prose">{task.revisions.at(-1)?.requirements}</p>{#each task.reports as report}<details open={report.id === task.latest_report}><summary>{report.outcome === 'delivered' ? 'Reported result' : report.outcome === 'uncertain' ? 'Uncertain effect' : 'Waiting'} · {actorName(data, report.actor)}</summary><p class="prose">{report.summary}</p>{#if report.resume_when}<p>Resume when: {report.resume_when}</p>{/if}{#each report.evidence as evidence}<p class="evidence">{evidence.observation}<br />{#if fileLink(data, evidence.reference, here)}<a href={fileLink(data, evidence.reference, here)}>{evidence.reference}</a>{:else}<code>{evidence.reference}</code>{/if}</p>{/each}</details>{/each}{#each task.assessments as assessment}<div class="assessment"><strong>{assessment.consumer === 'commander' ? 'Human assessment' : 'Technical assessment'} · {actorName(data, assessment.consumer)}</strong><p>{assessment.verdict} · {assessment.summary}</p></div>{/each}</section>{/each}
      {#if !tasks.length && !links.length}<p class="muted">A conversation does not need to become a task. Agent interpretations and related work appear here when useful.</p>{/if}
      {#if frame}<details><summary>Interpretation history</summary>{#each data.frames.filter(f => f.thread === thread.id) as old}<h4>{old.title}</h4><p class="prose">{old.summary}</p><p class="muted">{old.basis.coverage.count} messages considered · {new Date(old.recorded_at).toLocaleString()}</p>{#each old.evidence as e}<p>{e.observation}<br />{#if fileLink(data, e.reference, here)}<a href={fileLink(data, e.reference, here)}>{e.reference}</a>{:else}<code>{e.reference}</code>{/if}</p>{/each}{/each}</details>{/if}
      <Delivery {data} {thread} />
    {/if}
  </div>
  <Composer context={`thread.${thread.id}`} thread={thread.id} target={thread.target} {outbox} {upload} {loadImage} label="Message" placeholder="Continue this conversation…" />
</aside>
<style>
  .pane { position: fixed; top: max(var(--workspace-top, 48px), var(--visible-top, 0px)); right: 0; bottom: var(--keyboard, 0px); width: 560px; max-width: 100vw; z-index: 20; background: var(--bg); border-left: 1px solid var(--line-strong); display: flex; flex-direction: column; color: var(--fg); }
  header { padding: 8px 12px 0; display: flex; align-items: center; justify-content: space-between; gap: var(--g5); }.parent { margin: 0; font-size: var(--fs-tag); letter-spacing: .05em; color: var(--dim); min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }.close { background: none; font-size: var(--fs-title); padding: 0 6px; }
  h2 { font-size: var(--fs-read); font-weight: 700; line-height: 1.4; margin: 2px 12px; overflow-wrap: anywhere; }.owner { margin: 0 12px 2px; color: var(--dim); font-size: var(--fs-ui); line-height: 1.3; }
  nav { display: flex; margin: 0; padding: 0; border-bottom: 1px solid var(--line); }nav button { background: none; border-radius: 0; padding: 0 14px; min-height: var(--tap); font-size: var(--fs-body); color: var(--dim); border-bottom: 2px solid transparent; }nav button.active { color: var(--fg); font-weight: 700; border-bottom-color: var(--fg); text-decoration: underline; }
  .pane-body { padding: 8px 12px; overflow: auto; overscroll-behavior: contain; min-height: 30px; flex: 1; }.pane > :global(.composer) { flex-shrink: 1; min-height: 60px; overflow-y: auto; overscroll-behavior: contain; padding-bottom: calc(8px + var(--sb)); }.interpretation { border-left: 3px solid var(--line-strong); padding: 6px 10px; margin-bottom: 14px; font-size: var(--fs-body); line-height: 1.5; background: var(--row); }.interpretation p { margin: 3px 0; }.interpretation.stale { border-color: var(--need); background: var(--need-bg); }.eyebrow { font-size: var(--fs-tag); letter-spacing: .05em; color: var(--dim); }.stale .eyebrow { color: var(--need); }.next { color: var(--fg-muted); }
  section { margin-bottom: 16px; }h3 { font-size: var(--fs-read); }h4 { font-size: var(--fs-body); }.task { border-bottom: 1px solid var(--line); padding-bottom: 12px; }details { font-size: var(--fs-ui); margin: 10px 0; }summary { cursor: pointer; line-height: 1.5; }.prose { font-size: var(--fs-body); }code { font-size: var(--fs-ui); overflow-wrap: anywhere; }.linked { display: flex; gap: var(--g3); align-items: center; justify-content: space-between; font-size: var(--fs-body); }.linked button { font-size: var(--fs-ui); }.assessment { padding: 8px; background: var(--row); font-size: var(--fs-ui); margin-top: 10px; }.evidence { line-height: 1.5; overflow-wrap: anywhere; }
  @media (max-width: 650px) { .pane-body { padding: 10px 12px; }header { padding: 8px 12px 0; }h2 { margin: 4px 12px; }.owner { margin: 0 12px 6px; }nav button { padding: 0 10px; font-size: var(--fs-ui); } }
  @media (max-width: 650px), (pointer: coarse) { .close { min-width: var(--tap); min-height: var(--tap); }.owner a { display: inline-block; padding: 27px 0 2px; margin: -27px 0 -2px; } }
</style>
