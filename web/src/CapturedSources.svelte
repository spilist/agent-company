<script lang="ts">
  import type { Thread } from './workspace.ts';
  let { thread, root, token }: { thread: Thread; root: string; token: string } = $props();
  type Event = { id: string; timestamp: string; content: { type?: string; text?: string }[] };
  type Identity = { session: string; event: string };
  type Page = { task: string; state: string; reason?: string; head: string; coverage: string; count: number; messages: Event[]; next_offset: number | null; earlier_unknown?: boolean; origin_unknown?: boolean; earlier_access_incomplete?: boolean; nearest_input_unavailable?: boolean; nearest_verified_input?: Identity | null };
  let status = $state('loading'), reason = $state(''), events = $state<Event[]>([]), earlier = $state(false), origin = $state(false), accessIncomplete = $state(false), nearestUnavailable = $state(false);
  let captureHead = $state(''), captureCoverage = $state('');
  let nearestInput = $state<Identity | null>(null);
  let retry = $state(0);
  const task = $derived(thread.target.kind === 'task' ? thread.target.id : null);
  $effect(() => {
    const current = task, attempt = retry;
    void attempt;
    if (!current) return;
    const abort = new AbortController();
    status = 'loading'; reason = ''; events = []; earlier = false; origin = false; accessIncomplete = false; nearestUnavailable = false; captureHead = ''; captureCoverage = ''; nearestInput = null;
    void (async () => {
      let offset = 0, head = '', coverage = '', count = -1, size = 0, incomplete = false, nearestKey = '', nearest: Identity | null = null;
      const all: Event[] = [];
      try {
        for (;;) {
          const url: string = `${root.replace(/\/$/, '')}/api/task-sources/${encodeURIComponent(current)}?offset=${offset}`;
          const response: Response = await fetch(url, { headers: { Authorization: `Bearer ${token}` }, signal: abort.signal });
          if (!response.ok) throw new Error('Source context could not be loaded for this identity.');
          const page: Page = await response.json();
          if (page.task !== current) throw new Error('Source response does not match this task.');
          if (page.state === 'pending' || page.state === 'unknown') {
            if (offset !== 0) throw new Error('Source context changed while loading.');
            status = page.state; reason = page.reason ?? ''; return;
          }
          if (!['ready', 'partial'].includes(page.state) || typeof page.head !== 'string' || typeof page.coverage !== 'string' || !Number.isSafeInteger(page.count) || page.count < 0 || !Array.isArray(page.messages)) throw new Error('Source page is incomplete.');
          if (offset && (page.head !== head || page.coverage !== coverage || page.count !== count)) throw new Error('Source context changed while loading.');
          const candidate = page.nearest_verified_input ?? null;
          if (candidate !== null && (typeof candidate.session !== 'string' || typeof candidate.event !== 'string')) throw new Error('Nearest input identity is invalid.');
          const candidateKey = candidate === null ? '' : JSON.stringify([candidate.session, candidate.event]);
          if (offset && candidateKey !== nearestKey) throw new Error('Nearest input changed while loading.');
          nearestKey = candidateKey;
          nearest = candidate;
          head = page.head; coverage = page.coverage; count = page.count;
          if (!page.messages.every((event: Event) => event !== null && typeof event === 'object' && typeof event.id === 'string' && typeof event.timestamp === 'string' && Array.isArray(event.content) && event.content.every(part => part !== null && typeof part === 'object'))) throw new Error('Source page contains an unreadable event.');
          size += new TextEncoder().encode(JSON.stringify(page)).length;
          if (size > 16 * 1024 * 1024) throw new Error('Source context exceeds the reading limit.');
          all.push(...page.messages); incomplete ||= page.state === 'partial' || !!page.earlier_unknown || !!page.origin_unknown || !!page.earlier_access_incomplete || !!page.nearest_input_unavailable;
          earlier ||= !!page.earlier_unknown; origin ||= !!page.origin_unknown;
          accessIncomplete ||= !!page.earlier_access_incomplete; nearestUnavailable ||= !!page.nearest_input_unavailable;
          if (page.next_offset == null) {
            if (all.length !== count) throw new Error('Source context is incomplete.');
            if (nearest && !all.some(event => event.id === nearest!.event)) throw new Error('Nearest input is absent from the source pages.');
            events = all; nearestInput = nearest; captureHead = head; captureCoverage = coverage; status = incomplete ? 'partial' : 'ready'; return;
          }
          if (!Number.isSafeInteger(page.next_offset) || page.next_offset !== offset + page.messages.length || page.next_offset <= offset || page.next_offset >= count) throw new Error('Source cursor is invalid.');
          offset = page.next_offset;
        }
      } catch (error) {
        if (!abort.signal.aborted) { events = []; status = 'unknown'; reason = error instanceof Error ? error.message : 'Source context could not be loaded.'; }
      }
    })();
    return () => abort.abort();
  });
</script>
{#if task}
  <section class="context" aria-label="Captured source context">
    <strong>Captured source context · {status === 'ready' ? 'available' : status === 'partial' ? 'partial' : status === 'pending' ? 'pending' : status === 'loading' ? 'loading' : 'unknown'}</strong>
    <p>The mission's cited source may establish delegation authority. Which message is this work's request is unknown.</p>
    {#if status === 'ready' || status === 'partial'}
      <p>These messages come from one verified provider-session ancestry. Other sessions and whether each message relates to this work are unknown.</p>
      {#if accessIncomplete}<p>Earlier inputs are not available to this identity; only the nearest input can be shown when its origin is verified.</p>{/if}
      {#if nearestUnavailable}<p>The nearest input is unavailable because its origin could not be verified.</p>{/if}
      {#if earlier}<p>Earlier input is not fully known.</p>{/if}{#if origin}<p>Some input origins are unknown.</p>{/if}
      <details><summary>Capture identity</summary><p>Head <code>{captureHead}</code></p><p>Coverage <code>{captureCoverage}</code></p></details>
      <details><summary>Read captured messages ({events.length})</summary>
        {#each events as event (event.id)}
          <article><p>{event.timestamp} · <code>{event.id}</code>{#if nearestInput?.event === event.id} · Nearest verified human input before this tool call; relevance to this work is unknown{/if}</p>{#each event.content as part}{#if typeof part.text === 'string'}<p class="words">{part.text}</p>{:else}<p>Non-text content is not shown here.</p>{/if}{/each}</article>
        {/each}
      </details>
    {:else if status !== 'loading'}
      {#if reason}<p>{reason}</p>{/if}<button type="button" onclick={() => retry++}>Retry source context</button>
    {/if}
  </section>
{/if}
<style>
  .context { border-left: 2px solid var(--line-strong); margin: 6px 0; padding: 4px 8px; color: var(--fg-muted); font-size: var(--fs-ui); overflow-wrap: anywhere; }
  p { margin: 4px 0; } summary { cursor: pointer; } article { border-top: 1px solid var(--line); margin-top: 8px; padding-top: 4px; } .words { white-space: pre-wrap; font-size: var(--fs-body); } code { overflow-wrap: anywhere; } button { padding: 4px 8px; } @media (max-width: 650px), (pointer: coarse) { button { min-height: var(--tap); } }
</style>
