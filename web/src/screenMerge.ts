const mergePreviewField = (before: Record<string, unknown>, out: Record<string, unknown>, incoming: Record<string, unknown>, field: string, htmlField: string) => {
  if (incoming[`${field}_preview`] !== true) { delete out[`${field}_preview`]; return; }
  const old = before[field], next = out[field], wasPreview = before[`${field}_preview`] === true;
  if (typeof old === 'string' && typeof next === 'string' && old.length >= next.length && old.startsWith(next.replace(/…$/, ''))) {
    out[field] = old;
    if (!wasPreview) delete out[`${field}_preview`];
    if (!wasPreview && typeof before[htmlField] === 'string' && out[htmlField] === undefined) out[htmlField] = before[htmlField];
  }
};
export const mergeQuestion = (before: Record<string, unknown>, row: Record<string, unknown>, incoming: Record<string, unknown>) => {
  const out = { ...before, ...row };
  mergePreviewField(before, out, incoming, 'body', 'body_html');
  mergePreviewField(before, out, incoming, 'grounds', 'grounds_html');
  return out;
};
const mergeDecisionRow = (before: Record<string, unknown>, row: Record<string, unknown>, incoming: Record<string, unknown>) => {
  const out = { ...before, ...row };
  for (const field of ['question_body', 'answer_body']) {
    if (incoming[`${field}_preview`] !== true) { delete out[`${field}_preview`]; continue; }
    const old = before[field], next = out[field], wasPreview = before[`${field}_preview`] === true;
    if (typeof old === 'string' && typeof next === 'string' && old.length >= next.length && old.startsWith(next.replace(/…$/, ''))) {
      out[field] = old;
      if (!wasPreview) delete out[`${field}_preview`];
    }
  }
  return out;
};
export const mergeDecisions = (before: unknown, after: unknown) => {
  if (!Array.isArray(after)) return before;
  const old = new Map((Array.isArray(before) ? before as Record<string, unknown>[] : []).map(row => [JSON.stringify(row.question), row]));
  return (after as Record<string, unknown>[]).map(row => {
    const previous = old.get(JSON.stringify(row.question));
    return previous ? mergeDecisionRow(previous, { ...previous, ...row }, row) : row;
  });
};
export const mergeWikiRow = (before: Record<string, unknown>, row: Record<string, unknown>, incoming: Record<string, unknown>) => {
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
type Change = { i?: number } & ({ v: unknown } | { o: Record<string, Change>; d?: string[] } | { a: ([number, number] | Change)[] });
export function applyChange(old: unknown, change: Change): unknown {
  if ('v' in change) return change.v;
  if ('a' in change) return change.a.flatMap(row => Array.isArray(row) ? (old as unknown[]).slice(row[0], row[0] + row[1]) : [applyChange((old as unknown[])[row.i ?? -1], row)]);
  const out = { ...old as Record<string, unknown> };
  for (const key of change.d ?? []) delete out[key];
  for (const [key, value] of Object.entries(change.o)) out[key] = applyChange(out[key], value);
  return out;
}
