<script lang="ts">
  let { accepted, left, high = 1 }: { accepted: number; left: number; high?: number } = $props();
  const SIZE = 5, STEP = 6;
  const label = $derived(`${accepted} accepted, ${left} left`);
  const place = (at: number) => `M${Math.floor(at / high) * STEP} ${(at % high) * STEP}`;
  const marks = (count: number, from: number, mark: string) => Array.from({ length: count }, (_, i) => place(from + i) + mark).join('');
  const full = `h${SIZE}v${SIZE}h-${SIZE}z`, hollow = `${full}m1 1v3h3v-3z`;
</script>

<svg role="img" aria-label={label} width={Math.max(1, Math.ceil((accepted + left) / high)) * STEP} height={Math.min(high, accepted + left) * STEP}><title>{label}</title><path class="accepted" d={marks(accepted, 0, full)} /><path d={marks(left, accepted, hollow)} /></svg>

<style>
  svg { display: inline-block; flex: none; max-width: 100%; }
  path { fill: var(--fg-muted); }
  .accepted { fill: var(--work); }
</style>
