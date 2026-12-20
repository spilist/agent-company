import { number, record, text } from '../../vendor/overlord/web/src/protocol';
import { parseQuotas } from '../../vendor/overlord/web/src/quotas';

function optionalNumber(value: unknown): number | null {
  return value == null ? null : number(value);
}

function textOrNull(value: unknown): string | null {
  return value == null ? null : text(value);
}

function parseSpendWindow(raw: unknown) {
  if (raw == null) return null;
  const row = record(raw);
  return {
    limitMicros: number(row.limit_micros),
    spentMicros: number(row.spent_micros),
    remainingMicros: number(row.remaining_micros),
    resetsAt: number(row.resets_at),
  };
}

function parseCredit(wrapper: unknown) {
  const row = record(wrapper);
  const raw = row.snapshot;
  const snapshot = raw == null ? null : (() => {
    const s = record(raw);
    const key = record({
      status: s.key_status,
      suspension_reason: s.suspension_reason,
      spending_limit: s.spending_limit,
    });
    const spending = key.spending_limit == null ? null : (() => {
      const limit = record(key.spending_limit);
      return {
        enforcement: text(limit.enforcement),
        daily: parseSpendWindow(limit.daily),
        weekly: parseSpendWindow(limit.weekly),
        monthly: parseSpendWindow(limit.monthly),
        asOf: number(limit.as_of),
      };
    })();
    const modelCredits = s.model_credits;
    if (!Array.isArray(modelCredits)) throw Error('Missing model credits');
    return {
      currency: text(s.currency),
      balanceMicros: number(s.balance_micros),
      creditLimitMicros: optionalNumber(s.credit_limit_micros),
      availableMicros: number(s.available_balance_micros),
      modelCredits: modelCredits.map(raw => {
        const credit = record(raw);
        return { remainingMicros: number(credit.remaining_micros), expiresAt: number(credit.expires_at) };
      }),
      keyStatus: text(s.key_status),
      suspensionReason: textOrNull(s.suspension_reason),
      spendingLimit: spending,
    };
  })();
  return {
    host: text(row.host),
    cli: text(row.cli),
    checked: number(row.checked_at),
    fresh: row.fresh === true,
    observedAt: number(row.observed_at),
    error: textOrNull(row.error),
    snapshot,
  };
}

export function limits(value: unknown) {
  const rawSnapshot = record(value);
  const rows = rawSnapshot.accounts;
  if (!Array.isArray(rows)) throw Error('Missing accounts');
  const accounts = rows.map((raw, index) => {
    const row = record(raw);
    const account = parseQuotas({ updated_at: rawSnapshot.updated_at, accounts: [row] }).accounts[0]!;
    const ordinal = row.number == null ? undefined : number(row.number);
    const cli = typeof row.cli === 'string' ? row.cli : account.provider;
    return { ...account, index, cli, ordinal, shared: row.source === 'Shared', current: row.current === true };
  });
  const samples = Array.isArray(rawSnapshot.surveys) ? rawSnapshot.surveys : [];
  const surveys = samples.map(raw => {
    const row = record(raw);
    const q = record(row.quota);
    return {
      host: text(row.host), cli: text(row.cli), checked: number(row.checked_at),
      at: number(q.updated_at), reset: q.reset_at == null ? null : number(q.reset_at),
      fresh: row.fresh === true, positive: q.positive === true
    };
  });
  const rawCredits = Array.isArray(rawSnapshot.credits) ? rawSnapshot.credits : [];
  const credits = rawCredits.map(parseCredit);
  return { accounts, surveys, credits, collected: number(rawSnapshot.updated_at) };
}

export function elapsed(at: number, now: number) {
  return now - at > 1_200_000 || at - now > 120_000;
}

type Account = ReturnType<typeof limits>['accounts'][number];
export type Credit = ReturnType<typeof limits>['credits'][number];
type CreditSnapshot = NonNullable<Credit['snapshot']>;

export function condition(a: Account, now: number, failed: boolean) {
  if (a.windows.some(w => w.resetsAt && w.resetsAt * 1000 <= now)) return 'Reset passed';
  if (!a.windows.length) return 'No reading';
  if (elapsed(a.updatedAt, now) || failed) return 'Stale';
  return a.current ? '' : 'Unverified';
}

export function iso(at: number) {
  return new Date(at).toISOString();
}

export function usd(micros: number | null | undefined) {
  if (micros == null) return '—';
  const sign = micros < 0 ? '-' : '';
  return sign + '$' + (Math.abs(micros) / 1_000_000).toFixed(6);
}

export function creditError(error: string) {
  switch (error) {
    case 'unauthorized': return 'Key rejected';
    case 'suspended': return 'Key suspended';
    case 'unavailable': return 'Service unavailable';
    case 'invalid': return 'Invalid response';
    default: return 'Credit check failed';
  }
}

export function creditStale(c: Credit, now: number, failed: boolean) {
  return failed || !c.fresh || elapsed(c.observedAt, now) || elapsed(c.checked, now);
}

export function usableModelCredits(snapshot: CreditSnapshot, now: number) {
  return snapshot.modelCredits.filter(m => m.expiresAt > now && m.remainingMicros > 0);
}

export function creditFunds(c: Credit, now: number) {
  const snapshot = c.snapshot;
  return !!snapshot && (snapshot.availableMicros > 0 || usableModelCredits(snapshot, now).length > 0);
}

const WINDOWS = ['daily', 'weekly', 'monthly'] as const;

// A hard key spending window rejects calls (429 budget_exceeded) however much team funds remain. A reading that
// shows one reached is exhausted until its reset; once the reset passes with no newer reading it is unknown, not
// open. Soft enforcement and windows with room never block.
export function creditWindow(c: Credit, now: number) {
  const limit = c.snapshot?.spendingLimit;
  if (!limit || limit.enforcement !== 'hard') return { state: 'open' as const };
  const reached = WINDOWS.flatMap(name => {
    const w = limit[name];
    return w && w.remainingMicros <= 0 ? [{ name, resetsAt: w.resetsAt }] : [];
  });
  const live = reached.filter(w => w.resetsAt > now);
  if (live.length) return { state: 'exhausted' as const, name: live[0]!.name, resetsAt: Math.max(...live.map(w => w.resetsAt)) };
  if (reached.length) return { state: 'unknown' as const, name: reached[0]!.name, resetsAt: Math.max(...reached.map(w => w.resetsAt)) };
  return { state: 'open' as const };
}

export function creditUsable(c: Credit, now: number, failed = false) {
  if (creditStale(c, now, failed) || c.error || !c.snapshot) return false;
  if (c.snapshot.keyStatus !== 'active') return false;
  return creditFunds(c, now) && creditWindow(c, now).state === 'open';
}

export function creditLabel(c: Credit, now: number, failed = false) {
  if (creditStale(c, now, failed)) return 'Stale';
  if (c.error) return creditError(c.error);
  if (!c.snapshot) return 'No reading';
  if (c.snapshot.keyStatus === 'suspended') return 'Suspended';
  if (c.snapshot.keyStatus === 'active' && creditFunds(c, now)) {
    const window = creditWindow(c, now);
    if (window.state === 'exhausted') return 'Limit reached';
    if (window.state === 'unknown') return 'Limit unknown';
  }
  return creditUsable(c, now, failed) ? 'Active' : 'No credit';
}

export function creditSummary(c: Credit, now: number, failed = false) {
  const label = creditLabel(c, now, failed);
  if (!c.snapshot || c.error) return label;
  const parts = [usd(c.snapshot.balanceMicros), label];
  if (c.snapshot.availableMicros !== c.snapshot.balanceMicros) parts.push('Available ' + usd(c.snapshot.availableMicros));
  const credits = usableModelCredits(c.snapshot, now).length;
  if (credits) parts.push(credits + ' model credit' + (credits === 1 ? '' : 's'));
  return parts.join(' · ');
}
