<script lang="ts">
  import { rowsOf } from './goals.ts';
  import { actorName, addressOf, placeOf, type Workspace } from './workspace.ts';
  let { data, root, vocabulary }: { data: Workspace; root: string; vocabulary?: string } = $props();
  type Work = { task: string; title: string; thread: string | null };
  type Holder = { who: string; now: string; tasks?: Work[]; none?: boolean };
  const works = $derived(data.goals.flatMap(goal => rowsOf(data, goal).map(row => ({ ...row, phase: goal.work.find(w => w.task === row.task)?.phase }))));
  const main = $derived(data.main_brief?.main_session ?? null);
  const mine = $derived(data.actor === 'commander');
  const reports = (count: number) => `${count} ${count === 1 ? 'report' : 'reports'} to judge`;
  const judged = (by: string) => works.filter(w => w.phase === 'reported' && w.word === 'Waiting' && w.holder === by);
  function linked(id: string | null) {
    const thread = data.threads.find(t => t.id === id);
    return thread && addressOf(data, root, placeOf(data, thread), thread.id);
  }
  function commander(): Holder {
    if (!mine) return { who: 'Commander', now: 'what waits for the commander is not counted here' };
    const decisions = data.decisions?.length ?? 0, tasks = judged('commander');
    return { who: 'You', tasks, now: [decisions && `${decisions} ${decisions === 1 ? 'decision' : 'decisions'} on Home`, tasks.length && reports(tasks.length)].filter(Boolean).join(' · ') || 'no decision on Home and no report to judge' };
  }
  function officer(): Holder {
    if (!main) return { who: 'Nobody', now: 'messages wait until a session takes this role', none: true };
    const tasks = judged(main);
    return { who: actorName(data, main), tasks, now: tasks.length ? reports(tasks.length) : 'no report waits for its judgement' };
  }
  const takers = $derived(new Map(data.threads.flatMap(t => t.derived ?? []).flatMap(d => d.take?.current ? [[d.task, d.take.by] as const] : [])));
  function member(work: Work): Holder {
    const sortie = data.journal.tasks.find(t => t.id === work.task)?.current_sortie;
    const seen = (data.seat?.machines ?? []).filter(m => m.fresh).flatMap(m => (m.members ?? []).filter(x => x.task === work.task && x.class !== 'unknown').map(x => ({ ...x, host: m.host })));
    const took = takers.get(work.task), reading = seen.find(x => sortie && x.sortie === sortie) ?? seen.find(x => took && x.name === took);
    const by = took ?? reading?.name, host = reading?.host;
    return { who: by ? actorName(data, by) : 'Unknown', now: host ? `on ${host}` : `no current reading names the ${by ? 'machine' : 'worker'}`, tasks: [work] };
  }
  const roles = $derived.by(() => {
    const running = works.filter(w => w.phase === 'running').map(member);
    return [
      { label: 'Commander', duty: 'Sets intent and decides what is reserved to a person.', holders: [commander()] },
      { label: 'Operations officer', duty: 'Coordinates the work and judges the reports made to it.', holders: [officer()] },
      { label: 'Member', duty: 'Takes tasks and carries them out.', holders: running.length ? running : [{ who: 'Nobody', now: 'no task is taken' }] },
      { label: 'Task force', duty: 'Joins members for one mission.', holders: [{ who: 'None recorded', now: 'the board keeps no record of one' }] },
    ] satisfies { label: string; duty: string; holders: Holder[] }[];
  });
</script>

<section aria-label="Organisation">
  <h2>Organisation</h2>
  {#if vocabulary}<p><a href={vocabulary}>What each role owns</a></p>{/if}
  {#each roles as role (role.label)}
    <section aria-label={role.label}>
      <h3>{role.label}</h3>
      <p class="muted">{role.duty}</p>
      {#each role.holders as holder}
        {@const none = 'none' in holder && holder.none}
        <p class="holder" class:none><b>{none ? '▲ ' : ''}{holder.who}</b> <span>{holder.now}</span></p>
        {#if 'tasks' in holder}{#each holder.tasks ?? [] as work (work.task)}
          {@const href = linked(work.thread)}
          <p class="task">{#if href}<a {href}>{work.title}</a>{:else}{work.title}{/if}</p>
        {/each}{/if}
      {/each}
    </section>
  {/each}
</section>

<style>
  h2 { font-size: var(--fs-ui); color: var(--fg-muted); margin: 0; }
  h3 { font-size: var(--fs-ui); margin: var(--g5) 0 0; }
  p { margin: var(--g0) 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .holder span { color: var(--dim); }
  .task { padding-left: var(--g5); }
  .none, .none span { color: var(--need); }
  section > section:last-child { margin-bottom: var(--g8); }
</style>
