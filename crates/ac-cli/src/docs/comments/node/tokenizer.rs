pub(super) const TOKENIZER: &str = r#"
const fs = require('fs');
const path = require('path');
const ts = require('typescript');
const svelte = require('svelte/compiler');
const CssTokenizer = require('@csstools/css-tokenizer');
const svelteCompilerPath = require.resolve('svelte/compiler');
const acorn = require(require.resolve('acorn', { paths: [path.dirname(svelteCompilerPath)] }));
const { remove_typescript_nodes: removeTypescriptNodes } = require(
  path.join(path.dirname(svelteCompilerPath), '../src/compiler/phases/1-parse/remove_typescript_nodes.js'),
);
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
function tsComments(text, offset = 0) {
  const sf = ts.createSourceFile('x.ts', text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const tokens = [];
  function walk(node) {
    const children = node.getChildren(sf);
    if (children.length === 0) { tokens.push(node); return; }
    for (const child of children) walk(child);
  }
  walk(sf);
  const seen = new Map();
  const add = (ranges) => { for (const range of ranges || []) seen.set(range.pos, range); };
  for (const token of tokens) {
    add(ts.getLeadingCommentRanges(text, token.getFullStart()));
    add(ts.getTrailingCommentRanges(text, token.end));
  }
  add(ts.getLeadingCommentRanges(text, 0));
  add(ts.getTrailingCommentRanges(text, text.length));
  add(ts.getLeadingCommentRanges(text, sf.endOfFileToken.getFullStart()));
  const first = sf.statements.length ? sf.statements[0].getStart(sf) : text.length;
  return [...seen.values()].sort((a, b) => a.pos - b.pos)
    .map((range) => ({
      pos: offset + range.pos,
      end: offset + range.end,
      text: text.slice(range.pos, range.end),
      code: true,
      leading: range.pos < first,
    }));
}
function jsComments(text, offset = 0, sourceType = 'script') {
  const types = sourceType === 'both' ? ['script', 'module'] : [sourceType];
  const parsed = [];
  const partial = new Map();
  for (const type of types) {
    const ranges = [];
    try {
      acorn.parse(text, { ecmaVersion: 'latest', sourceType: type, allowHashBang: true, onComment: ranges });
      parsed.push(new Map(ranges.map((range) => [range.start + ':' + range.end, range])));
    } catch {
      if (sourceType !== 'both') for (const range of ranges) partial.set(range.start + ':' + range.end, range);
    }
  }
  let comments;
  if (parsed.length) {
    comments = parsed.length === types.length && types.length > 1
      ? new Map([...parsed[0]].filter(([key]) => parsed.slice(1).every((map) => map.has(key))))
      : parsed[0];
  } else {
    comments = partial;
    for (let start = 0; start < text.length;) {
      try {
        const ranges = [];
        const tokenizer = acorn.tokenizer(text.slice(start), { ecmaVersion: 'latest', allowHashBang: true, onComment: ranges });
        while (tokenizer.getToken().type.label !== 'eof') {}
        for (const range of ranges) comments.set((start + range.start) + ':' + (start + range.end), { start: start + range.start, end: start + range.end });
        break;
      } catch (error) {
        start += typeof error.pos === 'number' ? error.pos + 1 : text.length;
      }
    }
  }
  return [...comments.values()].map((range) => ({ pos: offset + range.start, end: offset + range.end }));
}

function cssCommentRanges(css) {
  const bom = css.charCodeAt(0) === 0xfeff ? 1 : 0;
  if (bom) css = css.slice(1);
  const comments = CssTokenizer.tokenize({ css })
    .filter(CssTokenizer.isTokenComment)
    .map((token) => [token[2], token[3] + 1]);
  return { bom, comments };
}
const javascriptScriptTypes = new Set([
  '', 'module',
  'application/ecmascript', 'application/javascript', 'application/x-ecmascript', 'application/x-javascript',
  'text/ecmascript', 'text/javascript', 'text/javascript1.0', 'text/javascript1.1', 'text/javascript1.2',
  'text/javascript1.3', 'text/javascript1.4', 'text/javascript1.5', 'text/jscript', 'text/livescript',
  'text/x-ecmascript', 'text/x-javascript',
]);
function regularScriptType(node) {
  if ((node.attributes || []).some((attr) => attr.type === 'SpreadAttribute')) return 'both';
  const type = (node.attributes || []).find((attr) => attr.type === 'Attribute' && attr.name.toLowerCase() === 'type');
  if (!type) return 'script';
  if (!Array.isArray(type.value)) return 'both';
  let text = '';
  for (const part of type.value) {
    if (part.type === 'Text') text += part.data;
    else if (part.type === 'ExpressionTag' && part.expression.type === 'Literal' && typeof part.expression.value === 'string') {
      text += part.expression.value;
    } else if (part.type === 'ExpressionTag' && part.expression.type === 'TemplateLiteral' && part.expression.expressions.length === 0) {
      text += part.expression.quasis.map((quasi) => quasi.value.cooked).join('');
    } else return 'both';
  }
  const value = text.split(';')[0].trim().toLowerCase();
  if (value === 'module') return 'module';
  return javascriptScriptTypes.has(value) ? 'script' : null;
}
function svelteComments(text) {
  const source = text.charCodeAt(0) === 0xfeff ? text.slice(1) : text;
  const ast = svelte.parse(text, { modern: true });
  const seen = new Map();
  const add = (start, end, code, svelteLeading = false) => {
    if (typeof start !== 'number' || typeof end !== 'number') return;
    const key = start + ':' + end;
    const known = seen.get(key);
    if (known) {
      known.svelteLeading ||= svelteLeading;
      return;
    }
    seen.set(key, { pos: start, end, code, text: source.slice(start, end), svelteLeading });
  };
  const scripts = [];
  const nestedScripts = [];
  const styles = [];
  const visited = new Set();
  function walk(node) {
    if (!node || typeof node !== 'object' || visited.has(node)) return;
    visited.add(node);
    if (node.type === 'Script' && node.content && typeof node.content.start === 'number' && typeof node.content.end === 'number') {
      scripts.push({ start: node.content.start, end: node.content.end });
    }
    const scriptType = node.type === 'RegularElement' && node.name.toLowerCase() === 'script' ? regularScriptType(node) : null;
    if (scriptType) {
      for (const child of node.fragment?.nodes || []) {
        if (child.type === 'Text' && typeof child.start === 'number' && typeof child.end === 'number') {
          nestedScripts.push({ start: child.start, end: child.end, sourceType: scriptType });
        }
      }
    }
    if (node.type === 'StyleSheet' && node.content && typeof node.content.start === 'number' && typeof node.content.end === 'number') {
      styles.push({ start: node.content.start, end: node.content.end });
    }
    if (node.type === 'Comment') add(node.start, node.end, false);
    if (Array.isArray(node.comments)) {
      for (const comment of node.comments) {
        if (comment && comment.type !== 'CSSComment' && typeof comment.start === 'number' && typeof comment.end === 'number') {
          add(comment.start, comment.end, true);
        }
      }
    }
    for (const key of Object.keys(node)) {
      if (key === 'loc' || key === 'parent' || key === 'comments') continue;
      const value = node[key];
      if (Array.isArray(value)) {
        for (const item of value) walk(item);
      } else if (value && typeof value === 'object') {
        walk(value);
      }
    }
  }
  walk(ast);
  const leadingVisited = new Set();
  function markLeading(node) {
    if (!node || typeof node !== 'object' || leadingVisited.has(node)) return;
    leadingVisited.add(node);
    if (Array.isArray(node.leadingComments)) {
      for (const comment of node.leadingComments) {
        if (comment && typeof comment.start === 'number' && typeof comment.end === 'number') {
          add(comment.start, comment.end, true, true);
        }
      }
    }
    for (const key of Object.keys(node)) {
      if (key === 'loc' || key === 'parent' || key === 'comments' || key === 'leadingComments') continue;
      const value = node[key];
      if (Array.isArray(value)) {
        for (const item of value) markLeading(item);
      } else if (value && typeof value === 'object') {
        markLeading(value);
      }
    }
  }
  for (const tree of [ast.fragment, ast.instance, ast.module]) {
    if (tree) markLeading(removeTypescriptNodes(tree));
  }
  for (const range of nestedScripts) {
    for (const comment of jsComments(source.slice(range.start, range.end), range.start, range.sourceType)) {
      add(comment.pos, comment.end, true);
    }
  }
  for (const style of styles) {
    const css = cssCommentRanges(source.slice(style.start, style.end));
    for (const comment of css.comments) {
      add(style.start + css.bom + comment[0], style.start + css.bom + comment[1], false);
    }
  }
  const all = [...seen.values()].sort((a, b) => a.pos - b.pos);
  const leading = (comment) => {
    const script = scripts.find((range) => comment.pos >= range.start && comment.pos <= range.end);
    if (!script) return false;
    let at = script.start;
    for (const other of all) {
      if (other === comment) break;
      if (other.pos >= script.start && other.pos < comment.pos && other.end <= script.end) {
        if (source.slice(at, other.pos).trim() !== '') return false;
        at = other.end;
      }
    }
    return source.slice(at, comment.pos).trim() === '';
  };
  return all.map((comment) => ({
    text: comment.text,
    code: comment.code,
    leading: comment.code && leading(comment),
    svelte_leading: comment.svelteLeading,
  }));
}
const output = input.map((file) => ({
  path: file.path,
  comments: file.language === 'svelte' ? svelteComments(file.text) : tsComments(file.text),
}));
process.stdout.write(JSON.stringify(output));
"#;
