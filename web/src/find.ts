export interface FoundMessage { thread: string; id: string; text: string }

export async function findMessages(root: string, token: string, text: string, signal: AbortSignal): Promise<FoundMessage[]> {
  const response = await fetch(`${root.replace(/\/$/, '')}/api/find?${new URLSearchParams({ text })}`, {
    headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.any([signal, AbortSignal.timeout(15000)])
  });
  if (!response.ok) throw new Error('Messages could not be searched');
  return (await response.json()).matches;
}
