export type IdentityAnswer = { credential: string } | 'refused' | 'unanswered';

async function read(endpoint: string): Promise<IdentityAnswer> {
  try {
    const response = await fetch(`${endpoint}/identity`, { signal: AbortSignal.timeout(10000) });
    if ([401, 403, 404].includes(response.status)) return 'refused';
    const credential: unknown = response.ok ? (await response.json()).credential : '';
    return typeof credential === 'string' && credential ? { credential } : 'unanswered';
  } catch { return 'unanswered'; }
}

export function identityReader(endpoint: string, epoch: () => number, settle: (answer: IdentityAnswer) => Promise<void>) {
  let asking = false;
  return async () => {
    if (asking) return;
    asking = true;
    const askedAt = epoch();
    try {
      const answer = await read(endpoint);
      if (askedAt === epoch()) await settle(answer);
    } finally { asking = false; }
  };
}
