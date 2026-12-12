export async function repositoryRequest(root: string, token: string, repo: string, name: 'repo-file' | 'repo-files', params: Record<string, string>, signal?: AbortSignal) {
  const query = new URLSearchParams({ repo, ...params });
  const response = await fetch(`${root.replace(/\/$/, '')}/api/${name}?${query}`, { headers: { Authorization: `Bearer ${token}` }, signal: signal ? AbortSignal.any([signal, AbortSignal.timeout(10000)]) : AbortSignal.timeout(10000) });
  if (!response.ok) throw new Error(`Unable to read files (${response.status}).`);
  return await response.json() as Record<string, unknown>;
}
