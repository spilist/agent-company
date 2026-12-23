import { stillBuilding } from './boardScope.ts';
import type { bySilence } from './silence.ts';
import type { Workspace } from './workspace.ts';

export interface Early { tag: string; answer: Workspace }

export async function recentFirst(endpoint: string, token: string, silence: ReturnType<typeof bySilence>, signal: AbortSignal): Promise<Early | number | undefined> {
  const headers = { Authorization: `Bearer ${token}`, 'AC-View': 'board', 'AC-Refresh': '1', 'AC-Wait': 'bounded', 'AC-Scope': 'recent', 'AC-Base': 'none' };
  const response = await fetch(`${endpoint}/state`, { headers, signal: AbortSignal.any([signal, silence.signal]) }).catch(() => undefined);
  const wait = response && await stillBuilding(response);
  if (typeof wait === 'number') return wait;
  const answer = response?.ok && await silence.json(response).catch(() => undefined) as Workspace | undefined;
  return response && answer && answer.own_messages && !answer.scope ? { tag: response.headers.get('AC-Base') ?? 'none', answer } : undefined;
}
