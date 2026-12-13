<script lang="ts">
  import { parentTitle, safeLink, type Target, type Workspace } from './workspace.ts';
  let { data, targets, visit, label }: { data: Workspace; targets: Target[]; visit: (target: Target) => void; label: string } = $props();
</script>
<details class="related">
  <summary>{label} · {targets.length}</summary>
  <ul>{#each targets as target}
    <li><button onclick={() => visit(target)}>Open {parentTitle(data, target)} board ↗</button>
      <p class="muted">{target.kind}{#if target.kind !== 'main'} · {target.id}{/if}</p>
      {#if target.kind === 'document'}
        <p>{#if safeLink(target.reference)}<a href={safeLink(target.reference)} target="_blank" rel="noreferrer">{target.reference}</a>{:else}<code>{target.reference}</code>{/if}</p>
        <p class="muted">Observed version: {target.version}</p>
        {#if target.anchor}<blockquote class="prose">{target.anchor}</blockquote>{/if}
      {/if}
    </li>
  {/each}</ul>
</details>
<style>
  .related { font-size: var(--fs-meta); margin-top: var(--g5); }summary { cursor: pointer; }ul { padding-left: var(--g7); }li { margin: var(--g5) 0; overflow-wrap: anywhere; }button { min-height: var(--tap); font-size: var(--fs-meta); text-align: left; }p { margin: var(--g2) 0; }blockquote { margin: var(--g3) 0; padding-left: var(--g4); border-left: 2px solid var(--line-strong); }
</style>
