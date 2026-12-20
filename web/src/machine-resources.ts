import { parseMetrics, type Sample } from '../../vendor/overlord/web/src/metrics';
import { elapsed } from './limits.ts';
import type { Machine, Listing } from './workspace.ts';
import { number, record, text } from '../../vendor/overlord/web/src/protocol';

export const historyMs = 15 * 60_000;
const maxGap = 90_000;
export type Metric = 'cpu' | 'mem' | 'gpu';

function count(raw: unknown) {
  const n = number(raw);
  if (!Number.isSafeInteger(n) || n < 0) throw Error('Invalid count');
  return n;
}

function observations(raw: unknown) {
  if (!raw) return null;
  try {
    const row = record(raw);
    if (!Array.isArray(row.samples) || row.samples.length > 181) return null;
    const metrics = parseMetrics({ ...row, capacity: 181 });
    if (metrics.samples.some((sample, i, samples) =>
      !Number.isSafeInteger(sample.at) || sample.at <= 0 || (i > 0 && sample.at <= samples[i - 1]!.at))) return null;
    return metrics;
  } catch { return null; }
}

export function resources(raw: unknown) {
  const data = record(raw);
  const end = count(data.read_at_ms);
  const seen = new Set<string>();
  if (!end || !Array.isArray(data.hosts)) throw Error('Invalid resource list');
  const hosts = data.hosts.map(rawHost => {
    const h = record(rawHost);
    const host = text(h.host);
    if (!host || seen.has(host) || typeof h.local !== 'boolean') throw Error('Invalid machine');
    seen.add(host);
    const panes = h.activity ? record(h.activity) : null;
    const slots = h.local && h.slots ? record(h.slots) : null;
    const starts = !h.local && h.peer_starts ? record(h.peer_starts) : null;
    return {
      host, local: h.local, metrics: observations(h.metrics),
      activity: panes ? {
        working: count(panes.working), waiting: count(panes.waiting), idle: count(panes.idle),
        unknown: count(panes.unknown), other: count(panes.other),
      } : null,
      slots: slots ? { held: count(slots.held), total: count(slots.total) } : null,
      starts: starts ? { registered: count(starts.registered), reserved: count(starts.reserved) } : null,
    };
  });
  return { end, hosts };
}

export type Roster = Pick<Machine, 'host' | 'local'>[];

function currentAgent(agent: Machine['agents'][number], at: number, issue?: string): Machine['agents'][number] {
  const pickup = agent.pickup === 'off' ? 'off' : 'unobserved';
  if (issue) return { ...agent, profile: null, route: null, availability: issue, pickup };
  const basis = agent.quota_basis;
  if (agent.availability === 'Fit' && basis &&
      (elapsed(basis.updated_at, at) || (basis.reset_at != null && basis.reset_at <= at))) {
    return { ...agent, availability: 'Quota expired', pickup };
  }
  return agent;
}

export function surveySeat(seat: Listing['seat'], at: number, roster?: Roster) {
  if (!seat?.machines) return seat;
  const machines = seat.machines.map((m): Machine => {
    const departed = roster !== undefined && !roster.some(h => h.host === m.host && h.local === m.local);
    const expired = m.fresh && (m.checked_at == null || elapsed(m.checked_at, at));
    const issue = departed ? 'Left roster' : expired ? 'Stale or clock mismatch' : undefined;
    const facts = m.facts && (departed || elapsed(m.facts.observed_at, at)) ? { ...m.facts, fresh: false } : m.facts;
    return {
      ...m, departed, fresh: m.fresh && !issue, facts,
      agents: m.agents.map(a => currentAgent(a, at, issue)),
    };
  });
  return { ...seat, machines };
}

export function series(samples: Sample[], key: Metric, end: number) {
  const latest = samples.at(-1);
  const age = latest && end - latest.at;
  const value = latest && age !== undefined && age >= 0 && age <= maxGap ? latest[key] : null;
  let line = '', area = '', previous = 0, x = 0;
  for (const sample of samples) {
    const v = sample[key];
    const inside = sample.at >= end - historyMs && sample.at <= end;
    const gap = !inside || v === null || sample.at - previous > maxGap;
    if (previous && gap) { area += 'V100H' + x + 'Z'; previous = 0; }
    if (!inside || v === null) continue;
    x = Math.round((sample.at - end + historyMs) / historyMs * 3000) / 10;
    const y = Math.round((100 - v) * 10) / 10;
    const step = (previous ? 'L' : 'M') + x + ' ' + y;
    line += step + (previous ? '' : 'h0');
    area += previous ? step : 'M' + x + ' 100V' + y;
    previous = sample.at;
  }
  if (previous) area += 'V100H' + x + 'Z';
  return { line, area, value, age, stale: age !== undefined && (age > maxGap || age < 0) };
}
