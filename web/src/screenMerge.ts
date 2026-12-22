const mergePreviewField = (before: Record<string, unknown>, out: Record<string, unknown>, incoming: Record<string, unknown>, field: string, htmlField: string) => {
  if (incoming[`${field}_preview`] !== true) return;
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
    if (incoming[`${field}_preview`] !== true) continue;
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
  if (!('html' in incoming) && out.html === null && out.observation === 'matching' && out.state === 'published') delete out.html;
  if (Array.isArray(incoming.decisions)) out.decisions = mergeDecisions(before.decisions, incoming.decisions);
  return out;
};
export const commentDigest = (row: Record<string, unknown>) => {
  const amended = row.amended as { digest?: string } | undefined;
  const source = row.source as { snapshot?: string } | undefined;
  return amended?.digest ?? source?.snapshot ?? '';
};
export const correction = (row: Record<string, unknown>) => (row.amended as { sequence?: number } | undefined)?.sequence ?? 0;
export const maxCursors = (before: Record<string, string> | undefined, next: Record<string, string>) => { const out = { ...before }; for (const [key, value] of Object.entries(next)) if (!out[key] || Number(value) > Number(out[key])) out[key] = value; return out; };
