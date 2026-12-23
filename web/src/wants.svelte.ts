import { getContext, setContext, untrack } from 'svelte';
import { unsent } from './publicationReading.ts';
import type { Workspace } from './workspace.ts';

type Want = (thread: string) => () => void;

export function wantedThreads(ask: (thread: string) => void) {
  const wants = new Map<string, number>();
  setContext<Want>('wants', thread => {
    wants.set(thread, (wants.get(thread) ?? 0) + 1);
    ask(thread);
    return () => {
      const left = wants.get(thread)! - 1;
      if (left) wants.set(thread, left); else wants.delete(thread);
    };
  });
  return wants;
}

export function wantThreads(threads: () => string[]) {
  const want = getContext<Want | undefined>('wants'), wanted = $derived([...new Set(threads())].sort().join('\n'));
  $effect(() => {
    const undo = wanted.split('\n').filter(Boolean).map(thread => untrack(() => want?.(thread)));
    return () => { for (const drop of undo) drop?.(); };
  });
}
export const wantPages = (data: () => Workspace | null) => wantThreads(() => data()?.wiki.publications.filter(unsent).map(page => page.thread) ?? []);
