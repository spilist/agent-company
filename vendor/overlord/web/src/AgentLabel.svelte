<script lang="ts">
  import AgentIcon from './AgentIcon.svelte';
  let { agent, title, account }: { agent: string; title: string; account?: number | undefined } = $props();
  const icon = $derived(agent === 'google' ? 'agy' : agent === 'opencode' ? 'go' : agent);
  const name = $derived(icon === 'agy' ? 'antigravity' : icon === 'go' ? 'opencode' : icon);
</script>

<span class="label" {title}><AgentIcon agent={icon} {account} /><span class="name">{name}</span></span>

<style>
 .label { display:flex; align-items:center; gap:6px; min-width:0; padding-right:9px; color:var(--fg); }
 .name { min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:calc(11px * var(--ui-scale, 1)); color:var(--fg-muted); }
</style>
