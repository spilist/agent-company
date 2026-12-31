import type { Comment, ThreadsState } from './threads.ts';

const mergePreviewField = (before: Record<string, unknown>, out: Record<string, unknown>, incoming: Record<string, unknown>, field: string) => {
  if (incoming[`${field}_preview`] !== true) { delete out[`${field}_preview`]; return; }
  const old = before[field], next = out[field], wasPreview = before[`${field}_preview`] === true;
  if (typeof old === 'string' && typeof next === 'string' && old.length >= next.length && old.startsWith(next.replace(/…$/, ''))) {
    out[field] = old;
    if (!wasPreview) delete out[`${field}_preview`];
  }
};
const mergeQuestion = (before: Record<string, unknown>, row: Record<string, unknown>, incoming: Record<string, unknown>, fields = ['body', 'grounds']) => {
  const out = { ...before, ...row };
  for (const field of fields) mergePreviewField(before, out, incoming, field);
  return out;
};
const mergeDecisions = (before: unknown, after: unknown) => {
  if (!Array.isArray(after)) return before;
  const old = new Map((Array.isArray(before) ? before as Record<string, unknown>[] : []).map(row => [JSON.stringify(row.question), row]));
  return (after as Record<string, unknown>[]).map(row => {
    const previous = old.get(JSON.stringify(row.question));
    return previous ? mergeQuestion(previous, row, row, ['question_body', 'answer_body']) : row;
  });
};
const mergeWikiRow = (before: Record<string, unknown>, row: Record<string, unknown>, incoming: Record<string, unknown>) => {
  const out = { ...before, ...row };
  if (before.digest !== incoming.digest) {
    if (incoming.content_omitted === true) delete out.content;
    if (incoming.html_omitted === true) delete out.html;
  }
  if (before.digest === incoming.digest) {
    if (incoming.content_omitted === true && typeof before.content === 'string') {
      out.content = before.content;
      delete out.content_omitted;
    }
    if (incoming.html_omitted === true && typeof before.html === 'string') {
      out.html = before.html;
      delete out.html_omitted;
    }
  }
  if (!('reviews' in incoming) && incoming.reviews_digest && before.reviews_digest !== incoming.reviews_digest) delete out.reviews;
  if (!('html' in incoming) && out.html === null && out.observation === 'matching' && out.state === 'published') delete out.html;
  if (Array.isArray(incoming.decisions)) {
    const unread = !incoming.decisions.length && before.html != null && !('html' in incoming) && incoming.html_omitted !== true;
    out.decisions = unread ? before.decisions : mergeDecisions(before.decisions, incoming.decisions);
  }
  return out;
};
export const isScreen = <T extends object>(data: T): data is T & { screen: true } => 'screen' in data && (data as { screen?: unknown }).screen === true;
export function screenHeaders(data: ThreadsState | null, selected: string): Record<string, string> {
  const headers: Record<string, string> = { 'AC-Refresh': '1' };
  if (!selected) return headers;
  headers['AC-Thread'] = selected;
  headers['AC-After-Amendment'] = data?.amendment_cursors?.[selected] ?? '0';
  const after = data?.comment_cursors?.[selected];
  if (after && after !== '0') headers['AC-After'] = after;
  return headers;
}
const rowsById = <T extends Record<string, unknown>>(oldRows: T[], newRows: T[], key: string, merge?: (before: T, row: T, incoming: T) => T): T[] => {
  const merged = [...oldRows];
  const at = new Map(merged.map((row, index) => [JSON.stringify(row[key]), index]));
  for (const row of newRows) {
    const id = JSON.stringify(row[key]);
    const index = at.get(id);
    if (index === undefined) {
      at.set(id, merged.length);
      merged.push(row);
      continue;
    }
    const before = merged[index]!;
    const both = { ...before, ...row } as T;
    merged[index] = merge ? merge(before, both, row) : both;
  }
  return merged;
};
const keptSummary = (before: Record<string, unknown>, row: Record<string, unknown>, incoming?: Record<string, unknown>) => {
  if (incoming?.cut === true && !before.cut) return before; if (incoming && !incoming.cut) delete row.cut;
  if (row.summary_preview === true && typeof before.summary === 'string' && typeof row.summary === 'string' && before.summary.startsWith(row.summary.replace(/…$/, ''))) {
    row = { ...row, summary: before.summary };
  }
  delete row.summary_preview;
  return row;
};
const commentDigest = (row: Record<string, unknown>) => {
  const amended = row.amended as { digest?: string } | undefined;
  const source = row.source as { snapshot?: string } | undefined;
  return amended?.digest ?? source?.snapshot ?? '';
};
const correction = (row: Record<string, unknown>) => (row.amended as { sequence?: number } | undefined)?.sequence ?? 0;
const mergeComment = (before: Record<string, unknown>, row: Record<string, unknown>, incoming: Record<string, unknown>) => {
  if (correction(incoming) < correction(before)) return before;
  const preview = incoming.preview === true, beforePreview = before.preview === true, same = commentDigest(before) === commentDigest(incoming);
  const out = { ...before, ...row };
  if (!preview) { delete out.preview; return out; }
  if (!beforePreview && same) {
    if (typeof before.body === 'string') out.body = before.body;
    if (before.amended) out.amended = before.amended;
    out.mark = before.mark; delete out.preview;
  } else {
    if (beforePreview && same && typeof before.body === 'string' && typeof incoming.body === 'string' && before.body.length > incoming.body.length && incoming.body.endsWith('…') && before.body.startsWith(incoming.body.slice(0, -1))) out.body = before.body;
    out.preview = true;
  }
  if (Array.isArray(before.images) && before.images.length && !(Array.isArray(incoming.images) && incoming.images.length)) out.images = before.images;
  return out;
};
const maxCursors = (before: Record<string, string> | undefined, next: Record<string, string>) => { const out = { ...before }; for (const [key, value] of Object.entries(next)) if (!out[key] || Number(value) > Number(out[key])) out[key] = value; return out; };
const mergeTask = (before: Record<string, unknown>, next: Record<string, unknown>) => {
  const out: Record<string, unknown> = { ...before, ...next };
  for (const key of ['revisions', 'reports', 'assessments', 'sorties']) {
    const oldRows = Array.isArray(before[key]) ? before[key] as Record<string, unknown>[] : [];
    const newRows = Array.isArray(next[key]) ? next[key] as Record<string, unknown>[] : [];
    if (!Array.isArray(next[key])) continue;
    const rows = rowsById(oldRows, newRows, key === 'revisions' ? 'revision' : 'id', keptSummary);
    out[key] = key === 'revisions'
      ? rows.sort((a, b) => Number(a.revision) - Number(b.revision))
      : rows.sort((a, b) => String(a.recorded_at ?? '').localeCompare(String(b.recorded_at ?? '')));
  }
  return out;
};
export function mergeScreen<T extends ThreadsState>(current: T, next: T & { screen?: true }): T {
  const update: Record<string, unknown> = { ...next as ThreadsState };
  delete update.screen;
  const merged: Record<string, unknown> = { ...current as ThreadsState, ...update, scope: next.scope };
  if (next.amendment_cursors) merged.amendment_cursors = maxCursors(current.amendment_cursors, next.amendment_cursors);
  if (next.comment_cursors) merged.comment_cursors = maxCursors(current.comment_cursors, next.comment_cursors);
  merged.screen_pending = next.screen_pending === true;
  if (Array.isArray(update.comments)) {
    merged.comments = rowsById(current.comments as unknown as Record<string, unknown>[], update.comments as Record<string, unknown>[], 'id', mergeComment)
      .sort((a, b) => Number(a.sequence) - Number(b.sequence));
  }
  delete merged.message_state;
  if (next.message_state) {
    const { thread, readers, uncovered, recent } = next.message_state;
    const by = new Map<string, { session: string; version: number }[]>();
    for (const { session, comments, amendments } of readers) {
      const edits = new Map(amendments);
      for (const id of comments) {
        const entries = by.get(id) ?? [];
        entries.push({ session, version: edits.get(id) ?? 0 });
        by.set(id, entries);
      }
    }
    const holders = (row: Comment) => (by.get(row.id) ?? [])
      .filter(({ version }) => version === (row.amended ? row.amended.sequence : 0))
      .map(({ session }) => session);
    const unseen = new Set(uncovered), fresh = new Set(recent);
    merged.comments = (merged.comments as ThreadsState['comments']).filter(row => next.screen_pending || row.thread !== thread || !row.preview).map(row => row.thread === thread ? { ...row, acknowledged_by: holders(row), mark: unseen.has(row.id) ? 'uncovered' : fresh.has(row.id) ? 'recent' : 'covered' } : row);
  }
  if (update.wiki && typeof update.wiki === 'object') {
    const before = current.wiki, after = update.wiki as ThreadsState['wiki'];
    merged.wiki = {
      ...before, ...after,
      proposals: rowsById(before.proposals as unknown as Record<string, unknown>[], after.proposals as unknown as Record<string, unknown>[], 'id', mergeWikiRow),
      publications: rowsById(before.publications as unknown as Record<string, unknown>[], after.publications as unknown as Record<string, unknown>[], 'id', mergeWikiRow),
    };
  }
  if (Array.isArray(update.questions)) merged.questions = rowsById(current.questions as unknown as Record<string, unknown>[], update.questions as unknown as Record<string, unknown>[], 'id', mergeQuestion);
  if (update.journal && typeof update.journal === 'object') {
    const before = current.journal, after = update.journal as ThreadsState['journal'];
    const oldTasks = new Map(before.tasks.map(task => [task.id, task as unknown as Record<string, unknown>]));
    const tasks = after.tasks.map(task => oldTasks.has(task.id) ? mergeTask(oldTasks.get(task.id)!, task as unknown as Record<string, unknown>) : task);
    merged.journal = { ...before, ...after, tasks, missions: after.missions ?? before.missions };
  }
  return merged as unknown as T;
}
