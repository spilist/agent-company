import { number, record, text } from '../../vendor/overlord/web/src/protocol';
import { parseQuotas } from '../../vendor/overlord/web/src/quotas';

export function limits(value: unknown) {
  const snapshot = record(value);
  const rows = snapshot.accounts;
  if (!Array.isArray(rows)) throw Error('Missing accounts');
  const accounts = rows.map((raw, index) => {
    const row = record(raw);
    const account = parseQuotas({ updated_at: snapshot.updated_at, accounts: [row] }).accounts[0]!;
    const ordinal = row.number == null ? undefined : number(row.number);
    const cli = typeof row.cli === 'string' ? row.cli : account.provider;
    return { ...account, index, cli, ordinal, shared: row.source === 'Shared', current: row.current === true };
  });
  const samples = Array.isArray(snapshot.surveys) ? snapshot.surveys : [];
  const surveys = samples.map(raw => {
    const row = record(raw);
    const q = record(row.quota);
    return {
      host: text(row.host), cli: text(row.cli), checked: number(row.checked_at),
      at: number(q.updated_at), reset: q.reset_at == null ? null : number(q.reset_at),
      fresh: row.fresh === true, positive: q.positive === true
    };
  });
  return { accounts, surveys, collected: number(snapshot.updated_at) };
}

// The server checks the generated rotation rule at read time. A displayed
// sample can expire while the next read is pending or the tab is suspended.
export function elapsed(at: number, now: number) {
  return now - at > 1_200_000 || at - now > 120_000;
}

type Account = ReturnType<typeof limits>['accounts'][number];

export function condition(a: Account, now: number, failed: boolean) {
  if (a.windows.some(w => w.resetsAt && w.resetsAt * 1000 <= now)) return 'Reset passed';
  if (!a.windows.length) return 'No reading';
  if (elapsed(a.updatedAt, now) || failed) return 'Stale';
  return a.current ? '' : 'Unverified';
}
