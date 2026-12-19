<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte';
  import { noticeEntry, type NoticeId } from './notices.ts';

  let { id, revision = 0, onclear, tag = 'p', class: className = '', children, ...rest }: {
    id: NoticeId;
    revision?: number;
    onclear?: () => void;
    tag?: string;
    class?: string;
    children: Snippet;
    [key: string]: unknown;
  } = $props();

  const entry = $derived(noticeEntry(id));
  const lifetime = $derived(entry.lifetime);
  const milliseconds = $derived(lifetime.kind === 'time'
    ? lifetime.ms
    : lifetime.kind === 'first-of'
      ? lifetime.triggers.find(trigger => trigger.kind === 'time')?.ms
      : undefined);
  const onInput = $derived(lifetime.kind === 'next-input'
    || (lifetime.kind === 'first-of' && lifetime.triggers.some(trigger => trigger.kind === 'next-input')));

  let visible = $state(true);
  let timer: ReturnType<typeof setTimeout> | undefined;

  function cancel() {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  }

  function dismiss() {
    cancel();
    if (!visible) return;
    visible = false;
    onclear?.();
  }

  $effect(() => {
    const sequence = revision;
    if (lifetime.kind === 'cause') return;
    cancel();
    visible = true;
    if (milliseconds !== undefined) {
      timer = setTimeout(() => {
        if (sequence === revision) dismiss();
      }, milliseconds);
    }
  });

  $effect(() => {
    if (!onInput || !visible) return;
    const act = () => dismiss();
    window.addEventListener('beforeinput', act, true);
    window.addEventListener('input', act, true);
    window.addEventListener('notice-input', act);
    return () => {
      window.removeEventListener('beforeinput', act, true);
      window.removeEventListener('input', act, true);
      window.removeEventListener('notice-input', act);
    };
  });

  onDestroy(cancel);
</script>

{#if visible}
  <svelte:element this={tag} role={entry.role === 'none' ? undefined : entry.role} class={`notice-item ${className}`.trim()} data-notice={id} {...rest}>{@render children()}</svelte:element>
{/if}
