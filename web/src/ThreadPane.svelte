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
  .pane { position: fixed; top: max(var(--workspace-top, 48px), var(--visible-top, 0px)); right: 0; bottom: var(--keyboard, 0px); width: 560px; max-width: 100vw; z-index: 20; background: #fff; border-left: 1px solid #ddd; display: flex; flex-direction: column; color: #1c1c1c; }
  header { padding: 8px 12px 0; display: flex; align-items: center; justify-content: space-between; gap: 12px; }.parent { margin: 0; font-size: 11px; color: #666; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }.close { border: 0; background: none; font-size: 20px; padding: 0 6px; }
  h2 { font-size: 17px; font-weight: 700; line-height: 1.4; margin: 2px 12px; overflow-wrap: anywhere; }.owner { margin: 0 12px 2px; color: #666; font-size: 12px; line-height: 1.3; }
  nav { display: flex; margin: 0; padding: 0 0 0 0; border-bottom: 1px solid #ddd; }nav button { border: 0; background: none; border-radius: 0; padding: 0 14px; min-height: 44px; font-size: 14px; color: #666; border-bottom: 3px solid transparent; }nav button.active { color: #1c1c1c; font-weight: 700; border-bottom-color: #1c1c1c; }
  .pane-body { padding: 8px 12px; overflow: auto; overscroll-behavior: contain; min-height: 30px; flex: 1; }.pane > :global(.composer) { flex-shrink: 1; min-height: 60px; overflow-y: auto; overscroll-behavior: contain; padding-bottom: calc(8px + env(safe-area-inset-bottom, 0px)); }.interpretation { border-left: 3px solid #bbb; padding: 6px 10px; margin-bottom: 14px; font-size: 13px; line-height: 1.5; background: #f7f7f7; }.interpretation p { margin: 3px 0; }.interpretation.stale { border-color: #b45309; background: #fdf3e3; }.eyebrow { font-size: 11px; color: #888; text-transform: lowercase; }.next { color: #555; }
  section { margin-bottom: 16px; }h3 { font-size: 15px; }h4 { font-size: 13px; }.task { border-bottom: 1px solid #ddd; padding-bottom: 12px; }details { font-size: 12px; margin: 10px 0; }summary { cursor: pointer; line-height: 1.5; }.prose { font-size: 13px; }code { font-size: 12px; overflow-wrap: anywhere; }.linked { display: flex; gap: 8px; align-items: center; justify-content: space-between; font-size: 13px; }.linked button { font-size: 12px; }.assessment { padding: 8px; background: #f6f6f6; font-size: 12px; margin-top: 10px; }.evidence { line-height: 1.5; overflow-wrap: anywhere; }
  @media (max-width: 650px) { .pane-body { padding: 10px 12px; }header { padding: 8px 12px 0; }h2 { font-size: 17px; margin: 4px 12px; }.owner { margin: 0 12px 6px; }nav button { padding: 0 10px; font-size: 13px; } }
  @media (max-width: 650px), (pointer: coarse) { .close { min-width: 44px; min-height: 44px; }.owner a { display: inline-block; padding: 27px 0 2px; margin: -27px 0 -2px; } }
</style>
