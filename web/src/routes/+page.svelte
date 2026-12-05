<script lang="ts">
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import TaskBoard from '../TaskBoard.svelte';
  import { can, threadTitle, type Submission, type Workspace } from '../workspace.ts';
  import Discussion from '../Discussion.svelte';
  import NewDiscussion from '../NewDiscussion.svelte';
  import Delegation from '../Delegation.svelte';

  let data = $state<Workspace | null>(null);
  let token = $state('');
  let connected = $state(false);
  let busy = $state(false);
  let error = $state('');
  let connectionError = $state('');
  let observation: AbortController | undefined;
  let updated = $state('');
  let title = $state('');
  let body = $state('');
  let requirements = $state('');
  let session = $state('');
  let consumer = $state('commander');
  let pending = $state<Submission | null>(null);
  let selected = $state('');
  let showNew = $state(false);
  let loaded = $state(false);
  const storageKey = 'ac.workspace.draft';
  const endpoint = `${resolve('/').replace(/\/$/, '')}/api`;
  const tasks = $derived(data?.journal.tasks ?? []);
  const reviewCount = $derived(tasks.filter(t => t.state.phase === 'reported').length);
  const selectedTask = $derived(tasks.find(t => t.id === selected));
  const selectedThread = $derived(data?.threads.find(t => t.id === selected));

  async function refresh() {
    if (!token) return;
    observation?.abort();
    const controller = new AbortController();
    observation = controller;
    try {
      const response = await fetch(`${endpoint}/state`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10000)]) });
      if (!response.ok) throw new Error(response.status === 401 ? 'The access key was not accepted.' : `Workspace unavailable (${response.status}).`);
      const snapshot: Workspace = await response.json();
      if (controller.signal.aborted) return;
      data = snapshot;
      connected = true;
      connectionError = '';
      updated = new Date().toLocaleTimeString();
      if (!session && data!.sessions.length) session = data!.sessions[0].id;
      if (!selected && data!.threads.length) selected = data!.threads[0].id;
    } catch (cause) {
      if (controller.signal.aborted) return;
      connected = false;
      connectionError = cause instanceof Error ? cause.message : String(cause);
    }
  }

  async function connect() {
    error = '';
    sessionStorage.setItem('ac.workspace.access', token);
    await refresh();
  }

  async function send(command: Record<string, unknown>, key: string = crypto.randomUUID()) {
    if (pending || busy) return false;
    pending = { key, command };
    localStorage.setItem(`ac.workspace.pending.${pending.key}`, JSON.stringify(pending));
    return await retry();
  }

  async function retry() {
    if (!pending || busy) return false;
    busy = true;
    error = '';
    try {
      const response = await fetch(`${endpoint}/commands`, {
        method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
        body: JSON.stringify(pending), signal: AbortSignal.timeout(15000),
      });
      const result = await response.json();
      if (!response.ok) {
        if (response.status === 409 || response.status === 400 || response.status === 422) {
          localStorage.removeItem(`ac.workspace.pending.${pending.key}`);
          pending = savedSubmission();
        }
        throw new Error(result.error ?? 'The operation was rejected. Refresh and review the current state.');
      }
      if (pending.command.operation === 'open') {
        selected = result.result.object;
        title = ''; body = ''; requirements = ''; showNew = false;
      }
      if (pending.command.operation === 'discuss') selected = result.result.thread;
      localStorage.removeItem(`ac.workspace.pending.${pending.key}`);
      pending = savedSubmission();
      await refresh();
      return true;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
      return false;
    } finally { busy = false; }
  }

  async function download(id: string, title: string) {
    try {
      const response = await fetch(`${endpoint}/wiki/${encodeURIComponent(id)}`, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(10000) });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? 'The verified Markdown is unavailable.');
      const url = URL.createObjectURL(new Blob([result.content], { type: 'text/markdown;charset=utf-8' }));
      const link = document.createElement('a'); link.href = url; link.download = `${title}.md`; link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (cause) { error = cause instanceof Error ? cause.message : String(cause); }
  }

  function savedSubmission(): Submission | null {
    const key = Object.keys(localStorage).sort().find(key => key.startsWith('ac.workspace.pending.'));
    return key ? JSON.parse(localStorage.getItem(key)!) : null;
  }

  onMount(() => {
    token = sessionStorage.getItem('ac.workspace.access') ?? '';
    try {
      const draft = JSON.parse(localStorage.getItem(storageKey) ?? '{}');
      title = draft.title ?? ''; body = draft.body ?? ''; requirements = draft.requirements ?? ''; session = draft.session ?? ''; consumer = draft.consumer ?? 'commander';
      pending = savedSubmission();
    } catch { error = 'A saved draft could not be read.'; }
    loaded = true;
    void refresh();
    const wake = () => { if (!document.hidden) void refresh(); };
    const timer = setInterval(wake, 3000);
    window.addEventListener('online', wake);
    document.addEventListener('visibilitychange', wake);
    return () => { observation?.abort(); clearInterval(timer); window.removeEventListener('online', wake); document.removeEventListener('visibilitychange', wake); };
  });

  $effect(() => {
    if (loaded) localStorage.setItem(storageKey, JSON.stringify({ title, body, requirements, session, consumer }));
  });
</script>

<svelte:head><title>Workspace · Agent Company</title><meta name="description" content="Shared requests, session work, evidence and consumer review." /></svelte:head>

<div class="shell">
  <header>
    <a class="wordmark" href={resolve('/')}>AC <span>AGENT COMPANY</span></a>
    <div class="connection"><span class:online={connected} class="dot"></span>{connected ? `Updated ${updated}` : data ? 'Disconnected · showing last observation' : 'Not connected'}{#if data}<button class="disconnect" onclick={() => { observation?.abort(); data = null; token = ''; connected = false; sessionStorage.removeItem('ac.workspace.access'); }}>Disconnect</button>{/if}</div>
  </header>
  <main>
    <div class="heading">
      <div><p class="eyebrow">SHARED WORKSPACE</p><h1>Intent into outcomes.</h1><p class="subhead">Requests, work and the evidence you need to decide.</p></div>
      {#if data && can(data, 'create')}<button class="primary" onclick={() => showNew = !showNew}>{showNew ? 'Close request form' : 'New request'}</button>{/if}
    </div>
    {#if !data}
      <section class="connect panel">
        <h2>Connect to the workspace</h2>
        <p>Use your commander or registered session credential.</p>
        <form onsubmit={event => { event.preventDefault(); void connect(); }}>
          <label>Access key<input type="password" autocomplete="off" bind:value={token} disabled={!loaded} required /></label>
          <button class="primary" type="submit" disabled={!loaded}>Connect</button>
        </form>
      </section>
    {:else}
      <div class="overview" aria-label="Workspace summary">
        <div><strong>{reviewCount}</strong><span>await consumer assessment</span></div>
        <div><strong>{tasks.filter(t => ['ready', 'running', 'waiting'].includes(t.state.phase)).length}</strong><span>in progress or queued</span></div>
        <div><strong>{data.sessions.length}</strong><span>registered sessions</span></div>
        <p>Sessions pick up assigned requests through their inbox. A registration does not indicate that a session is online.</p>
      </div>
      <p class="muted">Connected as {data.sessions.find(s => s.id === data?.actor)?.label ?? data.actor}</p>
      {#if can(data, 'create') && (showNew || !tasks.length)}
        <section class="panel request">
          <h2>What should happen?</h2>
          <form onsubmit={event => { event.preventDefault(); void send({ operation: 'open', title, body, requirements, session: session || null, consumer }); }}>
            <label>Title<input bind:value={title} maxlength="200" required placeholder="A short name for the outcome" /></label>
            <label>Your request<textarea bind:value={body} rows="4" required placeholder="Your original words will be preserved." maxlength="65536"></textarea></label>
            <label>Acceptance criteria<textarea bind:value={requirements} rows="3" required placeholder="What will you observe when this is done?" maxlength="65536"></textarea></label>
            <div class="form-bottom"><label>Assigned session<select bind:value={session}><option value="">Unassigned</option>{#each data.sessions as member}<option value={member.id}>{member.label} · {member.engine}</option>{/each}</select></label>
            <label>Named consumer<select bind:value={consumer}><option value="commander">Commander</option>{#each data.sessions as member}<option value={member.id}>{member.label}</option>{/each}</select></label>
            <button class="primary" disabled={busy || !!pending || !connected}>Submit request</button></div>
            {#if !data.sessions.length}<p>Register an existing Codex or Claude session with the local controller to receive work.</p>{/if}
          </form>
        </section>
      {/if}
      {#if can(data, 'create')}<NewDiscussion {data} {send} disabled={busy || !!pending || !connected} />{/if}
      {#if data.threads.length}
        <div class="work">
          <nav class="requests panel" aria-label="Requests">
            <h2>Conversations <span>{data.threads.length}</span></h2>
            {#each data.threads as thread (thread.id)}
              {@const task = tasks.find(t => t.id === thread.id)}
              <button class:chosen={thread.id === selected} onclick={() => selected = thread.id} aria-current={thread.id === selected ? 'true' : undefined}>
                <span class="task-title">{threadTitle(data, thread)}</span>
                <span class:review={task?.state.phase === 'reported'}>{task ? task.state.phase === 'reported' ? 'Needs consumer assessment' : task.state.phase === 'ready' ? 'Ready for pickup' : task.state.phase === 'accepted' ? 'Complete' : task.state.phase : thread.target.kind} · {thread.session ? 'Assigned' : 'Unassigned'}</span>
              </button>
            {/each}
          </nav>
          {#if selectedTask}{#key selectedTask.id}<TaskBoard {download} {data} task={selectedTask} {send} disabled={busy || !!pending || !connected} />{/key}{:else if selectedThread}{#key selectedThread.id}<Discussion {download} {data} thread={selectedThread} {send} disabled={busy || !!pending || !connected} />{/key}{/if}
        </div>
      {/if}
      <Delegation {data} {send} disabled={busy || !!pending || !connected} />
    {/if}
    {#if error || connectionError}<div class="notice error" role="alert">{error || connectionError}{#if data && !connected}<button onclick={() => void refresh()}>Reconnect</button>{/if}</div>{/if}
    {#if pending}<div class="notice" role="status">A submission has no confirmed receipt. Your original input is saved.<button disabled={busy} onclick={() => void retry()}>Retry saved submission</button></div>{/if}
  </main>
  <footer><span>One shared record. Explicit acceptance.</span><span>Agent Company · Local workspace</span></footer>
</div>

<style>
  :global(*) { box-sizing: border-box; }
  :global(body) { margin: 0; background: #f5f3ed; color: #203831; font-family: ui-sans-serif, system-ui, sans-serif; }
  :global(button), :global(input), :global(textarea), :global(select) { font: inherit; }
  :global(button) { cursor: pointer; border: 1px solid #bdc9c0; border-radius: 7px; background: #fffefa; color: #244a3d; padding: 10px 15px; }
  :global(button:hover) { background: #eaf0e8; }
  :global(button:disabled) { opacity: .5; cursor: default; }
  :global(button.primary) { background: #265c48; color: white; border-color: #265c48; }
  :global(button.primary:hover) { background: #164633; }
  :global(a) { color: #28604c; text-underline-offset: 3px; }
  :global(:focus-visible) { outline: 3px solid #ba872b; outline-offset: 3px; }
  :global(label) { display: grid; gap: 7px; font-size: .86rem; font-weight: 600; }
  :global(input), :global(textarea), :global(select) { width: 100%; min-width: 0; padding: 11px 12px; border: 1px solid #cbd2ca; border-radius: 6px; color: #203831; background: #fffefa; }
  :global(textarea) { resize: vertical; line-height: 1.55; }
  :global(form) { display: grid; gap: 18px; }
  :global(h2) { font-size: 1.15rem; font-weight: 650; margin: 0 0 20px; }
  :global(h3) { font-size: .9rem; margin: 22px 0 9px; }
  :global(.panel) { border: 1px solid #d7ddd4; border-radius: 10px; background: #fcfbf7; padding: 25px; min-width: 0; }
  :global(.prose) { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.65; }
  :global(.muted) { color: #6b796f; font-size: .85rem; }
  .shell { max-width: 1380px; margin: 0 auto; padding: 0 44px; }
  header { height: 86px; border-bottom: 1px solid #d7ddd4; display: flex; justify-content: space-between; align-items: center; gap: 16px; }
  .wordmark { font-size: 1.55rem; font-weight: 750; text-decoration: none; display: flex; gap: 14px; align-items: center; }
  .wordmark span { font-size: .7rem; letter-spacing: .17em; }
  .connection { display: flex; gap: 8px; align-items: center; font-size: .75rem; color: #67776d; }
  .disconnect { padding: 4px 7px; font-size: .7rem; }
  .dot { width: 7px; height: 7px; border-radius: 50%; background: #b88b46; flex: 0 0 7px; }
  .dot.online { background: #4d8a61; }
  .heading { margin: 44px 0 32px; display: flex; align-items: center; justify-content: space-between; gap: 20px; }
  .eyebrow { font-size: .7rem; letter-spacing: .16em; font-weight: 700; color: #73816f; }
  h1 { font-family: ui-serif, Georgia, serif; font-weight: 500; font-size: clamp(2rem, 4vw, 2.8rem); margin: 10px 0; letter-spacing: -.025em; }
  .subhead { color: #6b796f; margin: 0; font-size: .9rem; }
  .connect { max-width: 510px; margin-bottom: 80px; }
  .connect p { line-height: 1.6; color: #6b796f; }
  .overview { display: flex; gap: 40px; padding: 22px 0 30px; border-top: 1px solid #d7ddd4; }
  .overview > div { display: grid; gap: 4px; min-width: 105px; }
  .overview strong { font-size: 1.8rem; font-weight: 500; }
  .overview span { font-size: .76rem; color: #6b796f; }
  .overview p { margin: 0 0 0 auto; align-self: center; max-width: 310px; font-size: .78rem; line-height: 1.6; color: #73816f; }
  .request { margin-bottom: 28px; }
  .form-bottom { display: flex; gap: 20px; justify-content: space-between; align-items: end; }
  .form-bottom label { flex: 1; max-width: 420px; }
  .work { display: grid; grid-template-columns: 285px minmax(0,1fr); gap: 24px; align-items: start; }
  .requests { padding: 20px 12px; }
  .requests h2 { display: flex; justify-content: space-between; padding: 0 10px; font-size: .9rem; }
  .requests h2 span { color: #73816f; }
  .requests button { width: 100%; text-align: left; display: grid; gap: 10px; border-color: transparent; background: transparent; padding: 16px 12px; }
  .requests button.chosen { background: #edf1e8; border-color: #d6dfd0; }
  .requests button span { font-size: .75rem; color: #6b796f; }
  .requests button .task-title { font-size: .9rem; color: #284136; font-weight: 600; overflow-wrap: anywhere; }
  .requests .review { color: #a16c15; }
  .notice { position: sticky; bottom: 20px; padding: 15px 18px; background: #fcf2d8; border: 1px solid #d3b879; border-radius: 8px; margin-top: 22px; font-size: .85rem; display: flex; gap: 14px; align-items: center; justify-content: space-between; }
  .error { background: #f9ece4; border-color: #d2a98c; }
  footer { display: flex; justify-content: space-between; gap: 20px; margin: 55px 0 24px; font-size: .7rem; color: #7e887d; }
  @media (max-width: 760px) {
    .shell { padding: 0 18px; }
    header { height: 72px; }
    .wordmark span { display: none; }
    .heading { margin: 28px 0 24px; align-items: start; flex-direction: column; }
    .overview { gap: 22px; flex-wrap: wrap; }
    .overview > div { min-width: 70px; }
    .overview p { max-width: none; margin: 0; }
    .work { grid-template-columns: 1fr; gap: 16px; }
    .requests { max-height: 300px; overflow: auto; }
    .form-bottom { flex-direction: column; align-items: stretch; }
    .form-bottom label { max-width: none; }
    :global(.panel) { padding: 20px; }
    footer { flex-direction: column; gap: 8px; }
    .notice { flex-direction: column; align-items: stretch; }
  }
</style>
