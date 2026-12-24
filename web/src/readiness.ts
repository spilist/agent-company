import type { Session } from '../../vendor/overlord/web/src/protocol';
import type { Listing, Machine } from './workspace.ts';

type Agent = Machine['agents'][number];
export type Verdict = [reason: string, explanation: string];

const profiles: Partial<Record<NonNullable<Agent['profile']>, (name: string) => Verdict>> = {
  login_required: name => ['login needed', `That machine is not signed in to ${name}. Use the board login decision to sign in on that machine. The next status check closes it.`],
  missing: name => ['not installed', `The worker could not find ${name} on its PATH, nor through the login shell, which is asked only when SHELL names sh, bash, zsh, dash or ksh.`],
  unresolved: name => ['profile needs setup', `The profile set for ${name} on that machine cannot be read: it needs a NAME.config.toml or a [profiles] entry of that name. Nothing starts on the default sign-in instead.`],
  auth: name => ['profile needs setup', `The profile set for ${name} on that machine uses an authentication method other than env_key, or another provider, endpoint or credential setting ac cannot bind to an account. Nothing starts.`],
  own: name => ['profile needs setup', `The own login route of ${name} on that machine is overridden in config.toml by a profile, provider, endpoint, login or workspace setting, so ac cannot verify it as its own login. Nothing starts until the override is removed or that profile is chosen.`],
  unchosen: name => ['profile needs setup', `That machine has ${name} profiles, or a config.toml that cannot be read, and ac is told none. Set AC_WORKER_PROFILE_${name.toUpperCase()} in its service or tick environment to the profile to run, or to - for the default sign-in. Nothing starts until then.`],
  keyless: name => ['key missing', `The provider key of the ${name} profile is not readable in the ac vault of that machine. There, import a .env that sets its variable with: ac vault import ac worker-${name}. Use one line, bare or in plain quotes without a backslash.`],
  go_login: () => ['usage unreadable', 'Signed in to Go. Usage unavailable.'],
  unverified: () => ['login not verified', 'Could not verify the CLI login.'],
};
const reasons: Record<string, Verdict> = {
  Skipped: ['skipped in Settings', 'Excluded for this machine or for every machine in Settings → Automatic starts.'],
  'Unreadable configuration': ['needs setup', 'Could not read the worker configuration.'],
  'Disabled, account mismatch or invalid model': ['needs setup', 'Check the enabled CLI, account and model.'],
  'No free-first model pair': ['needs setup', 'Upgrade older workers and set the free-first OpenCode model pair on this machine.'],
  'Observer unknown': ['monitoring unknown', 'Could not check session monitoring.'],
  'Observer unavailable': ['not monitored', 'Overlord cannot monitor this CLI.'],
  'Quota unknown': ['no quota reading', 'No quota reading is available for this account.'],
  'Quota expired': ['quota reading expired', 'The quota reading expired. A fresh check is needed.'],
  'Quota exhausted': ['limit reached', 'The usage limit has been reached. Wait for the quota to reset.'],
  'Stale or clock mismatch': ['check is old', 'The check expired or the machine clocks disagree.'],
  'No reading': ['not checked', 'No current CLI check is available.'],
  'Profile not allowed': ['not on the allowlist', "This profile has no usage reading. To allow starts without one, add the account that ac worker list shows on that machine to its worker-agents.json as an enabled entry."],
  'CLI not found by the service': ['not found by Overlord', 'Check the PATH of the Overlord service on that machine.'],
};

function fit(a: Agent, credit: string | undefined): Verdict {
  if (credit === 'Stale') return ['credit unknown', "There is no current OpenGateway credit reading for this machine. Starts still follow its account allowlist."];
  if (credit && credit !== 'Active') return [credit.toLowerCase(), "OpenGateway credit cannot be spent now. Starts still follow this machine's account allowlist."];
  if (a.name === 'opencode') return ['', 'Eligible for a free start. The worker checks the model list at launch and enables Go only with verified credit.'];
  if (a.route && !a.route.readable) return ['', "It starts without a usage reading because that machine's allowlist names the profile's account."];
  return ['', 'Login, model, monitoring and quota checks passed.'];
}

export function verdict(a: Agent, credit: string | undefined): Verdict {
  const settled = a.availability === 'CLI not found by the service' || (a.availability === 'Skipped' && a.profile !== 'missing');
  if (!settled && a.profile && profiles[a.profile]) return profiles[a.profile]!(a.name);
  return a.availability === 'Fit' ? fit(a, credit) : reasons[a.availability] ?? [a.availability.toLowerCase(), a.availability];
}

export function load(m: Machine): number | undefined {
  const value = m.fresh && m.facts?.fresh ? m.facts.load_per_mille : undefined;
  return value == null ? undefined : Math.round(value / 10);
}

export function overloaded(data: Listing, m: Machine): boolean {
  if (m.local && data.seat?.enabled && data.seat.reason?.startsWith('overloaded')) return true;
  return !!data.home?.machines?.some(line => {
    const [host, ...parts] = line.split(' · ');
    return host === m.host && parts.includes('overloaded');
  });
}

const words: Record<string, string> = { needs_you: 'waiting for you', error: 'failed' };
export function activity(sessions: readonly Session[] | null | undefined): { said: string; working: readonly Session[]; warn: string[] } {
  if (!sessions) return { said: 'Sessions unavailable', working: [], warn: [] };
  const states = Map.groupBy(sessions.filter(s => s.agent !== 'shell'), s => s.pendingQuestions > 0 ? 'needs_you' : s.state);
  const count = (state: string) => `${states.get(state)!.length} ${words[state] ?? state}`;
  const calm = [...states.keys()].filter(state => !words[state] && state !== 'idle').toSorted((a, b) => Number(b === 'working') - Number(a === 'working'));
  const warn = Object.keys(words).filter(state => states.has(state)).map(count);
  return { said: calm.map(count).join(' · ') || (warn.length ? '' : states.size ? 'Idle' : 'No agents'), working: states.get('working') ?? [], warn };
}
