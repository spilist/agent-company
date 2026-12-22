<script lang="ts">
  import Notice from './Notice.svelte';
  import { addressOf, isSettled, placeOf, repositoryAddress, stamp, type Workspace } from './workspace.ts';
  import { goalOutcomeLabel } from './outcome.ts';
  import { latestShown, moreShown, productDetail } from './board.generated.ts';
  import { products, type Placed, type Product } from './products.ts';
  let { data, root, open, zoom, enter, repo = '' }: { repo?: string; data: Workspace; root: string; open: (thread: string) => void; zoom: (key: string) => void; enter: (slug: string) => void } = $props();
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const shown = $derived(products(data).filter(p => !repo || p.slug === repo));
  // How many accepted rows each product shows: the first few in Lean `acceptedRank` order (`latestShown`), more on request.
  let expanded = $state<Record<string, boolean>>({});
  let showing = $state<Record<string, number>>({});
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;
  // A row opens the conversation of its task, or the board of its goal when the task has none.
  const link = (row: Placed) => {
    const thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === row.work.task);
    const board = `mission:${row.goal.mission}`;
    return thread ? { href: addressOf(data, root, placeOf(data, thread), thread.id), go: () => open(thread.id) } : { href: addressOf(data, root, board), go: () => zoom(board) };
  };
  // Linked work its goal's pulse already draws above (level 0 draws every unsettled goal) is not listed again.
  const linked = (row: Placed) => row.place === 'linked' && (repo || !row.goal.pulse?.turns.some(t => t.task === row.work.task));
  // The open-goal count goes to the first of those goals where Goals draws it, on this screen.
  function toGoals(mission: string) {
    const goal = document.querySelector<HTMLElement>(`.goals [data-goal="${CSS.escape(mission)}"]`);
    goal?.scrollIntoView({ block: 'start' }); goal?.querySelector<HTMLElement>('.goal-head a')?.focus({ preventScroll: true });
  }
</script>

{#snippet history(slug: string, areasKnown: boolean)}
  {@const goals = data.goals.filter(g => g.repository === slug && isSettled(g))}
  {#if goals.length}
    <details class="history" bind:open={expanded[slug]}>
      <summary>{plural(goals.length, 'closed goal')} · {goals.reduce((n, g) => n + g.dropped, 0)} cancelled</summary>
      <ul>
        {#each goals as goal (goal.mission)}
          {@const key = `mission:${goal.mission}`}
          {@const area = data.boards.list.find(b => b.kind === 'area' && b.goals.includes(goal.mission))}
          <li data-history={goal.mission}>
            {#if data.boards.list.some(b => b.key === key)}
              <a href={addressOf(data, root, key)} onclick={e => inside(e, () => zoom(key))}>{goal.title}</a>
            {:else}{goal.title} <Notice id="product-board-missing" tag="span">Board unavailable</Notice>{/if}
            <span class="fact">{goalOutcomeLabel(goal.outcome)} · {area?.title ?? (areasKnown ? 'No area' : 'Areas unknown')} · {goal.met} accepted · {goal.dropped} cancelled</span>
            {#if goal.pulse?.last}
              {goal.pulse.latest_known ? ' · Last accepted' : ' · Accepted'}
              {#if goal.pulse.last.at}<time datetime={goal.pulse.last.at}>{stamp(goal.pulse.last.at)}</time>{:else} · time not recorded{/if}
            {/if}
            {#each goal.work.filter(w => w.phase === 'cancelled' && w.title !== goal.title) as work (work.task)}
              <div>Cancelled · {work.title} · {work.repository}</div>
            {/each}
          </li>
        {/each}
      </ul>
    </details>
  {/if}
{/snippet}
{#snippet row(item: Placed)}
  {@const go = link(item)}
  <li data-task={item.work.task}><a href={go.href} onclick={e => inside(e, go.go)}><span class="title">{item.work.title}</span>
    <span class="fact">{#if item.accepted}accepted <time datetime={item.accepted.at}>{stamp(item.accepted.at)}</time> by {item.accepted.by}{:else if item.work.phase === 'accepted'}acceptance time not recorded{:else}{item.work.standing}{/if}{#if item.place === 'linked'}{` · for ${item.goal.title} in ${item.goal.repository}`}{/if}</span></a></li>
{/snippet}
{#snippet acceptances(product: Product, count: number)}
  <h3>Accepted work <span class="count">{product.accepted.length} accepted here</span></h3>
  <ul data-accepted>{#each product.accepted.slice(0, count) as item (item.work.task)}{@render row(item)}{/each}</ul>
  <p class="more">{#if product.accepted.length > count}<button class="all" onclick={() => showing[product.slug] = count + moreShown}>Show {Math.min(moreShown, product.accepted.length - count)} more</button>{/if}{#if count > latestShown}<button class="all" onclick={() => showing[product.slug] = latestShown}>Show fewer</button>{/if}</p>
{/snippet}
<div class="products" aria-label="Products">
  {#each shown as product (product.slug)}
    {@const repository = data.repositories.find(r => r.slug === product.slug)!}
    {@const name = `${product.slug} repository`}
    {@const count = showing[product.slug] ?? latestShown}
    {#if product.line}
      <section class="product quiet" data-repository={product.slug} aria-label={name}>
        {#if !repo}<h2><a href={repositoryAddress(root, product.slug)} onclick={e => inside(e, () => enter(product.slug))}>{product.slug}</a></h2>{/if}
        <p class="state">No open goal or work{#if product.accepted[0] && count === latestShown && !expanded[product.slug]}{@const last = product.accepted[0]}{@const go = link(last)}{' · Accepted '}<a href={go.href} onclick={e => inside(e, go.go)}>{last.work.title}</a>{#if last.accepted}{' '}<time datetime={last.accepted.at}>{stamp(last.accepted.at)}</time>{:else}{' · acceptance time not recorded'}{/if}{#if last.place === 'linked'}{` · for ${last.goal.title} in ${last.goal.repository}`}{/if}{#if product.accepted.length > 1}{' · '}<button class="all" onclick={() => showing[product.slug] = latestShown + moreShown}>All {product.accepted.length} accepted here</button>{/if}{/if}{#if !repository.areas.length}{' · Areas unknown'}{/if}{#if !repository.checkout}{' · No checkout on this server.'}{/if}</p>
        {#if expanded[product.slug] && product.accepted.length && count === latestShown}
          <button class="all" onclick={() => showing[product.slug] = latestShown + moreShown}>All {product.accepted.length} accepted here</button>
        {/if}
        {#if count > latestShown}<div class="listed">{@render acceptances(product, count)}</div>{/if}
        {@render history(product.slug, repository.areas.length > 0)}
      </section>
    {:else}
      <section class="product plot" data-repository={product.slug} aria-label={name}>
        {#if !repo}<h2><a href={repositoryAddress(root, product.slug)} onclick={e => inside(e, () => enter(product.slug))}>{product.slug}</a></h2>{/if}
        <p class="line">{#if product.open.length || product.closing.length}<button class="jump" onclick={() => toGoals((product.open[0] ?? product.closing[0]).mission)}>{plural(product.open.length, 'open goal')}{product.closing.length ? ` · ${product.closing.length} closed with open questions` : ''} ↑</button>{:else}0 open goals{/if} · {plural(product.conversations, 'conversation')}{#if repository.areas.length}{' · '}{plural(repository.areas.length, 'area')}{:else}{' · Areas unknown'}{/if}</p>
        {#if !repository.checkout}<p class="line">No checkout on this server.</p>{/if}
        {#if product.owners.length && productDetail(product.open.length > 0)}<p class="next" data-next>Waiting on {product.owners.map(o => `${o.who} ${o.count}`).join(' · ')}</p>{/if}
        {#if product.held}<p class="next">On hold {product.held}</p>{/if}
        {#if product.queued}<p class="next">In queue {product.queued}</p>{/if}
        {#if product.running.some(linked)}
          <h3>Work here for goals of other products</h3>
          <ul data-linked>{#each product.running.filter(linked) as item (item.work.task)}{@render row(item)}{/each}</ul>
        {/if}
        {#if product.accepted.length}{#if productDetail(product.open.length > 0) || showing[product.slug]}{@render acceptances(product, count)}{:else}<p class="more"><button class="all" data-accepted-open onclick={() => showing[product.slug] = latestShown}>{product.accepted.length} accepted here ▸</button></p>{/if}{/if}
        {@render history(product.slug, repository.areas.length > 0)}
      </section>
    {/if}
  {/each}
</div>

<style>
  .history { flex-basis: 100%; min-width: 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  summary { cursor: pointer; padding: var(--g3) 0; }
  .history li { border-top: 1px solid var(--line); }
  .products { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 480px), 1fr)); gap: var(--g7) var(--g6); align-items: start; padding: var(--g6) 0 var(--g3); }
  .product.plot { border: 2px solid var(--line-strong); border-radius: var(--r-l); padding: var(--g5); min-width: 0; }
  .product.quiet { grid-column: 1 / -1; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g3); min-width: 0; }
  @media (max-width: 650px) { .products { grid-template-columns: minmax(0, 1fr); gap: var(--g5) 0; } }
  h2 { display: table; max-width: var(--width-heading); margin: calc(-1 * var(--g5)) 0 var(--g3); padding: 0 var(--g2); background: var(--bg); font-size: var(--fs-read); font-weight: 700; line-height: 1.35; overflow-wrap: anywhere; }
  .quiet h2 { display: block; margin: 0; padding: 0; }
  h2 a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
  .listed { flex-basis: 100%; }
  .count { font-weight: 400; color: var(--dim); }
  .more { display: flex; gap: var(--g5); margin: 0; }
  .more:empty { display: none; }
  h3 { display: flex; align-items: center; gap: var(--g3); min-height: var(--g6); margin: var(--g4) 0 0; font-size: var(--fs-ui); font-weight: 600; }
  .line, .state, .next { margin: var(--g1) 0 0; color: var(--dim); font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .state a { color: inherit; }
  .next { color: var(--need); }
  .jump, .all { padding: 0; border: 0; background: none; color: inherit; font: inherit; text-decoration: underline; text-align: left; }
  .all { font-weight: 400; color: var(--dim); }
  ul { margin: var(--g1) 0 0; padding: 0; list-style: none; }
  li { padding: var(--g1) 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  li a { display: flex; flex-wrap: wrap; gap: 0 var(--g3); align-items: baseline; min-width: 0; color: var(--fg); text-decoration: none; }
  li .title { text-decoration: underline; text-underline-offset: .15em; }
  .fact { color: var(--dim); }
  @media (max-width: 650px), (pointer: coarse) { .jump, .all, .state a { display: inline-flex; align-items: center; min-height: var(--tap); } li a { align-content: center; min-height: var(--tap); } }
</style>
