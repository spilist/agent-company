<script lang="ts">
  import type { Square } from './workspace.ts';
  let { squares }: { squares: Square[] } = $props();
  const glyph: Record<Square, string> = { met: '■', unmet: '□', undecided: '■', dropped: '□' };
  const word: Record<Square, string> = { met: 'met', unmet: 'not met', undecided: 'undecided', dropped: 'dropped' };
  const reading = $derived((['met', 'unmet', 'undecided', 'dropped'] as Square[]).map(s => [squares.filter(q => q === s).length, word[s]] as const).filter(([n]) => n).map(([n, w]) => `${n} ${w}`).join(', '));
</script>
<span class="squares" role="img" aria-label={`Completion conditions: ${reading || 'none'}`} title={reading}>{#each squares as square}<span data-square={square}>{glyph[square]}</span>{/each}</span>
<style>
  .squares { display: inline-flex; flex-wrap: wrap; gap: 2px; font-size: var(--fs-body); line-height: 1; letter-spacing: 0; }
  [data-square='met'] { color: var(--work); }
  [data-square='unmet'] { color: var(--fg-muted); }
  [data-square='undecided'] { color: var(--need); font-weight: 700; }
  [data-square='dropped'] { color: var(--dim); opacity: .55; }
</style>
