import { stamp, type HomeBlock, type Workspace } from './workspace.ts';

const LABELS: Record<HomeBlock['state'], string> = { stopped: 'Blocked', verify_failed: 'Blocked', queue_blocked: 'Blocked', unknown: 'Unknown', waiting: 'Waiting', on_hold: 'On hold', queued: 'Queued' };
const ORDER = ['Blocked', 'Unknown', 'Waiting', 'On hold', 'Queued'];
const HOLDS: Record<string, string> = { landing: 'new work waits for finished reports to land', slots_full: 'every worker slot is in use', overloaded: 'this machine is overloaded' };

export type Cause = { key: string; label: string; reason: string; rows: HomeBlock[] };

export function causes(blocked: HomeBlock[]): Cause[] {
  const found = new Map<string, Cause>();
  for (const row of blocked) {
    const label = LABELS[row.state] ?? 'Waiting';
    const reason = row.reason.replace(` · ${row.task}`, '');
    const shared = reason.replace(/ until \S+ \S+ UTC/, '');
    const key = shared ? `${label} ${shared}` : row.task;
    const cause = found.get(key);
    if (cause) { cause.rows.push(row); cause.reason = shared; } else found.set(key, { key, label, reason, rows: [row] });
  }
  return [...found.values()].sort((a, b) => ORDER.indexOf(a.label) - ORDER.indexOf(b.label));
}

export function pickup(seat: Workspace['seat'], ready: number): string {
  const reason = (seat?.reason ?? '').replace(/ \(at [^)]*\)/, '');
  const state = !seat ? 'is unknown' : !seat.enabled ? 'is off' : seat.failing ? `is failing: ${reason || 'reason not recorded'}` : HOLDS[reason] ? `on · ${HOLDS[reason]}` : 'on';
  return `Automatic pickup ${state}${ready ? ` · ${ready} ready ${ready === 1 ? 'task waits' : 'tasks wait'}` : ''}`;
}

const OUTCOMES: Record<string, string> = { ...HOLDS, no_work: 'no task was ready', already_held: 'nothing new to start', tick_busy: 'the check before it was still running' };
export function lastChecked(seat: NonNullable<Workspace['seat']>): string {
  if (!seat.reason) return 'Not checked yet.';
  const [, reason, at, rest] = /^(.*) \(at (\d{4}-\S+ \S+) UTC\)(.*)$/s.exec(seat.reason) ?? [];
  if (!at) return `Cannot check: ${seat.reason}`;
  const said = OUTCOMES[reason!] ?? reason!.replace(/^starting .*/, 'a worker was started').replace(/^ready_held: /, 'ready work could not start: ');
  return `Last checked ${stamp(at.replace(' ', 'T') + 'Z')}: ${said}${rest}`;
}
