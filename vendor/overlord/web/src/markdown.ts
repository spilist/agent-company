// A small Markdown reader for file previews. It produces a tree, never HTML: the
// preview builds elements from it, so nothing a file contains can become markup
// on this page. Raw HTML in a document is shown as the text it is. Covers what
// READMEs and agent-written notes use; anything else stays readable as text.
import { Budget, LIMIT, parseInline, readInline, type Inline } from './markdown-inline';

export { parseInline, type Inline };
export interface Item {
  checked: boolean | null;
  n?: number;
  c: Block[];
}
export type Block =
  | { t: 'heading'; level: number; c: Inline[] }
  | { t: 'p'; c: Inline[] }
  | { t: 'code'; lang: string; v: string }
  | { t: 'math'; v: string }
  | { t: 'list'; ordered: boolean; start: number; items: Item[] }
  | { t: 'quote'; c: Block[] }
  | { t: 'table'; align: ('left' | 'center' | 'right' | '')[]; head: Inline[][]; rows: Inline[][][] }
  | { t: 'hr' };

// Separate the fence from its info string: adjacent whitespace repetitions here
// made an invalid fence followed by spaces/backticks backtrack quadratically.
const FENCE = /^ {0,3}(`{3,}|~{3,})([^`]*)$/;
const MATH_DOLLAR = /^ {0,3}\$\$(.*)$/;
const MATH_BRACKET = /^ {0,3}\\\[(.*)$/;
const HEADING = /^ {0,3}(#{1,6})(?:\s+(.*?))?(?:\s+#+)?\s*$/;
const RULE = /^ {0,3}([-*_])(?:\s*\1){2,}\s*$/;
const ITEM = /^(\s*)([-*+]|\d{1,9}[.)])(?:\s+(.*)|\s*)$/;
const QUOTE = /^ {0,3}>\s?/;
const TYPED_RULE = /^ {0,3}([-*])(?:\s*\1){2,}\s*$/;
const TYPED_ITEM =
  /^(\s*)([-*](?!\s+[-+]?[$₩€£¥]?[\d.,]+\s*\S{0,3}\s*$)|(?:0|[1-9]\d?)\.(?!\s+\d{1,4}[.)](?:\s|$)))\s+(\S.*)$/;
const TYPED_QUOTE = /^ {0,3}>(?:\s|$)/;
const TYPED_SURE_QUOTE = /^ {0,3}>\s+(?![-+~=≈<>$₩€£]*\s*[.,]?\d)\S/;
const TYPED_HEADING = /^ {0,3}(#{1,6})\s+(\S.*)$/;
const itemOf = (line: string, typed: boolean): RegExpExecArray | null => (typed ? TYPED_ITEM : ITEM).exec(line);
const isQuote = (line: string, typed: boolean): boolean => (typed ? TYPED_QUOTE : QUOTE).test(line);
const startsQuote = (line: string, next: string, typed: boolean): boolean =>
  isQuote(line, typed) &&
  (!typed || TYPED_SURE_QUOTE.test(line) || (!line.replace(QUOTE, '').trim() && TYPED_SURE_QUOTE.test(next)));
const isRule = (line: string, typed: boolean): boolean => (typed ? TYPED_RULE : RULE).test(line);
const headingOf = (line: string, typed: boolean): RegExpExecArray | null =>
  (typed ? TYPED_HEADING : HEADING).exec(line);
const divider = (line: string): boolean =>
  line
    .trim()
    .replace(/^\|/, '')
    .replace(/\|$/, '')
    .split('|')
    .every((cell) => /^:?-+:?$/.test(cell.trim()));
const indent = (line: string): number => /^\s*/.exec(line)![0].replace(/\t/g, '    ').length;
/** The cells of a table row; a pipe inside code or escaped is not a separator. */
function cells(line: string): string[] {
  const out: string[] = [];
  let cell = '',
    code = false;
  const body = line.trim().replace(/^\|/, '').replace(/\|$/, '');
  for (let i = 0; i < body.length; i++) {
    const char = body[i]!;
    if (char === '\\' && body[i + 1] === '|') {
      cell += '|';
      i++;
    } else if (char === '`') {
      code = !code;
      cell += char;
    } else if (char === '|' && !code) {
      out.push(cell.trim());
      cell = '';
    } else cell += char;
  }
  out.push(cell.trim());
  return out;
}

export function parseMarkdown(source: string, typed = false): Block[] {
  try {
    return parseBlocks(source.replace(/\r\n?/g, '\n').split('\n'), new Budget(source.length, typed), 0);
  } catch (e) {
    if (e !== LIMIT) throw e;
    return [typed ? { t: 'p', c: [{ t: 'text', v: source }] } : { t: 'code', lang: '', v: source }];
  }
}
const UNDERLINE = /^ {0,3}(=+|-+)\s*$/;
const startsTable = (line: string, next: string, typed: boolean): boolean =>
  line.includes('|') && (!typed || next.includes('|')) && divider(next);
const startsBlock = (line: string, next: string, typed: boolean): boolean =>
  FENCE.test(line) ||
  (typed ? startsTable(line, next, typed) : MATH_DOLLAR.test(line) || MATH_BRACKET.test(line)) ||
  headingOf(line, typed) !== null ||
  isRule(line, typed) ||
  startsQuote(line, next, typed) ||
  itemOf(line, typed) !== null;

function readMathBlock(
  lines: readonly string[],
  start: number,
  rest: string,
  closeToken: '$$' | '\\]',
): { block: Block; next: number } {
  const trimmed = rest.trim();
  if (trimmed.endsWith(closeToken) && trimmed.length > closeToken.length) {
    return { block: { t: 'math', v: trimmed.slice(0, -closeToken.length).trim() }, next: start + 1 };
  }
  const body: string[] = trimmed ? [trimmed] : [];
  let i = start + 1;
  for (; i < lines.length; i++) {
    const cur = lines[i]!;
    if (cur.trim() === closeToken) return { block: { t: 'math', v: body.join('\n').trim() }, next: i + 1 };
    if (cur.trimEnd().endsWith(closeToken)) {
      const before = cur.trimEnd().slice(0, -closeToken.length).trimEnd();
      if (before) body.push(before);
      return { block: { t: 'math', v: body.join('\n').trim() }, next: i + 1 };
    }
    body.push(cur);
  }
  return { block: { t: 'math', v: body.join('\n').trim() }, next: i };
}

function readFenceBlock(
  lines: readonly string[],
  start: number,
  fence: RegExpExecArray,
  typed: boolean,
): { block: Block; next: number } {
  const info = fence[2]!.trim(),
    said = typed && !/^[\w+#.-]*$/.test(info);
  const body: string[] = said ? [info] : [],
    mark = fence[1]!,
    closes = new RegExp(`^ {0,3}\\${mark[0]!}{${mark.length},}\\s*$`);
  let i = start + 1;
  for (; i < lines.length && !closes.test(lines[i]!); i++) body.push(lines[i]!);
  const lang = said ? '' : (info.split(/\s/, 1)[0] ?? '');
  if (!typed && lang.toLowerCase() === 'math') return { block: { t: 'math', v: body.join('\n').trim() }, next: i + 1 };
  return { block: { t: 'code', lang, v: body.join('\n') }, next: i + 1 };
}
function readQuoteBlock(
  lines: readonly string[],
  start: number,
  budget: Budget,
  depth: number,
): { block: Block; next: number } {
  const body: string[] = [];
  let i = start;
  for (; i < lines.length && isQuote(lines[i]!, budget.typed); i++) body.push(lines[i]!.replace(QUOTE, ''));
  return { block: { t: 'quote', c: parseBlocks(body, budget, depth + 1) }, next: i };
}
function continuesListItem(lines: readonly string[], i: number, minIndent: number): boolean {
  const line = lines[i]!;
  if (line.trim()) return indent(line) >= minIndent;
  const after = lines[i + 1];
  return Boolean(after?.trim()) && indent(after!) >= minIndent;
}
function readListItemBody(
  lines: readonly string[],
  start: number,
  base: number,
  item: RegExpExecArray,
): { body: string[]; next: number } {
  // What belongs to the item: its first line and all that is indented under it.
  const inner = base + item[2]!.length + 1,
    minIndent = Math.min(inner, base + 2),
    body = [item[3] ?? ''];
  let i = start + 1;
  for (; i < lines.length; i++) {
    if (!continuesListItem(lines, i, minIndent)) break;
    const next = lines[i]!;
    body.push(next.trim() ? next.slice(Math.min(/^\s*/.exec(next)![0].length, inner)) : '');
  }
  return { body, next: i };
}
function skipBlankBetweenItems(lines: readonly string[], start: number, base: number): number {
  let i = start;
  while (i < lines.length && !lines[i]!.trim() && ITEM.test(lines[i + 1] ?? '') && indent(lines[i + 1]!) === base) i++;
  return i;
}
function readListBlock(
  lines: readonly string[],
  start: number,
  first: RegExpExecArray,
  ctx: { budget: Budget; depth: number },
): { block: Block; next: number } {
  const { budget, depth } = ctx;
  const ordered = /\d/.test(first[2]!),
    base = indent(lines[start]!),
    items: Item[] = [];
  let i = start;
  while (i < lines.length) {
    budget.node();
    const item = itemOf(lines[i]!, budget.typed);
    // Another bullet character or number style starts another list.
    if (!item || indent(lines[i]!) !== base || item[2]!.at(-1) !== first[2]!.at(-1)) break;
    const { body, next } = readListItemBody(lines, i, base, item);
    const task = /^\[([ xX])\]\s+/.exec(body[0]!);
    if (task) body[0] = body[0]!.slice(task[0].length);
    items.push({
      checked: task ? task[1] !== ' ' : null,
      c: parseBlocks(body, budget, depth + 1),
      ...(budget.typed && ordered ? { n: Number.parseInt(item[2]!, 10) } : {}),
    });
    i = skipBlankBetweenItems(lines, next, base);
  }
  return {
    block: { t: 'list', ordered, start: ordered ? Number(/\d+/.exec(first[2]!)![0]) : 1, items },
    next: i,
  };
}
function parseAlign(cell: string): 'left' | 'center' | 'right' | '' {
  if (cell.startsWith(':') && cell.endsWith(':')) return 'center';
  if (cell.endsWith(':')) return 'right';
  if (cell.startsWith(':')) return 'left';
  return '';
}
const isRow = (line: string, edged: boolean): boolean => (edged ? /^\s*\|/ : /\|/).test(line);
function readTableBlock(
  lines: readonly string[],
  start: number,
  budget: Budget,
  depth: number,
): { block: Block; next: number } {
  const inlines = (source: string): Inline[] => readInline(source, budget, depth + 1);
  const head = cells(lines[start]!),
    align = cells(lines[start + 1]!).map(parseAlign),
    rows: Inline[][][] = [];
  let i = start + 2;
  const edged = budget.typed && /^\s*\|/.test(lines[start]!);
  for (; i < lines.length && isRow(lines[i]!, edged); i++) {
    const row = cells(lines[i]!);
    if (budget.typed) while (row.length < head.length) row.push('');
    rows.push(budget.typed ? row.map(inlines) : head.map((_, column) => inlines(row[column] ?? '')));
  }
  return {
    block: { t: 'table', align: head.map((_, column) => align[column] ?? ''), head: head.map(inlines), rows },
    next: i,
  };
}
const continuesParagraph = (line: string, next: string, typed: boolean): boolean =>
  Boolean(line.trim()) && !startsBlock(line, next, typed) && (typed || !UNDERLINE.test(line));
function readParagraphOrSetext(
  lines: readonly string[],
  start: number,
  budget: Budget,
  depth: number,
): { block: Block; next: number } {
  const inlines = (source: string): Inline[] => readInline(source, budget, depth + 1);
  const line = lines[start]!,
    { typed } = budget,
    body = [line];
  let i = start + 1;
  while (i < lines.length && continuesParagraph(lines[i]!, lines[i + 1] ?? '', typed)) body.push(lines[i++]!);
  // "Title" over a row of = or - is a heading too.
  const under = typed ? null : UNDERLINE.exec(lines[i] ?? '');
  if (under && body.length === 1) {
    return {
      block: { t: 'heading', level: under[1]!.startsWith('=') ? 1 : 2, c: inlines(line.trim()) },
      next: i + 1,
    };
  }
  return {
    block: { t: 'p', c: inlines((typed ? body : body.map((part) => part.replace(/^\s+/, ''))).join('\n')) },
    next: i,
  };
}
function parseBlockAt(
  lines: readonly string[],
  i: number,
  budget: Budget,
  depth: number,
): { block: Block; next: number } {
  const line = lines[i]!,
    following = lines[i + 1] ?? '',
    { typed } = budget;
  const fence = FENCE.exec(line);
  if (fence) return readFenceBlock(lines, i, fence, typed);
  const dollarMath = typed ? null : MATH_DOLLAR.exec(line);
  if (dollarMath) return readMathBlock(lines, i, dollarMath[1]!, '$$');
  const bracketMath = typed ? null : MATH_BRACKET.exec(line);
  if (bracketMath) return readMathBlock(lines, i, bracketMath[1]!, '\\]');
  const heading = headingOf(line, typed);
  if (heading)
    return {
      block: { t: 'heading', level: heading[1]!.length, c: readInline(heading[2] ?? '', budget, depth + 1) },
      next: i + 1,
    };
  if (isRule(line, typed)) return { block: { t: 'hr' }, next: i + 1 };
  if (startsQuote(line, following, typed)) return readQuoteBlock(lines, i, budget, depth);
  const first = itemOf(line, typed);
  if (first) return readListBlock(lines, i, first, { budget, depth });
  if (startsTable(line, following, typed)) return readTableBlock(lines, i, budget, depth);
  return readParagraphOrSetext(lines, i, budget, depth);
}
function parseBlocks(lines: readonly string[], budget: Budget, depth: number): Block[] {
  budget.enter(depth);
  budget.spend(lines.reduce((length, line) => length + line.length + 1, 0));
  const blocks: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    budget.node();
    if (!lines[i]!.trim()) {
      i++;
      continue;
    }
    const { block, next } = parseBlockAt(lines, i, budget, depth);
    blocks.push(block);
    i = next;
  }
  return blocks;
}
