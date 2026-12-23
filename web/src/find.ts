import type { Workspace } from './workspace.ts';

export interface FoundMessage { thread: string; id?: string; page?: string; text: string }
export const heard = (data: Workspace) => data.threads.map(t => `${t.coverage.digest}:${t.latest_sequence}`).join();

export async function findMessages(root: string, token: string, text: string, signal: AbortSignal, links?: 'pages' | 'all'): Promise<FoundMessage[]> {
  const response = await fetch(`${root.replace(/\/$/, '')}/api/find?${new URLSearchParams({ text, ...links && { links } })}`, {
    headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.any([signal, AbortSignal.timeout(15000)])
  });
  if (!response.ok) throw new Error('Messages could not be searched');
  return (await response.json()).matches;
}
