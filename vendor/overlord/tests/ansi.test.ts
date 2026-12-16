import assert from 'node:assert/strict';
import { test } from 'node:test';
import { awaitingEcho, cellWidth, graphemes, trimTrailingSpaces } from '../web/src/ansi';

test('trailing spaces are trimmed around final escape sequences, like the lookahead it replaces, in linear time', () => {
  const reference = (line: string): string => line.replace(/ +(?=(?:\x1b\[[0-?]*[ -/]*[@-~])*$)/g, '');
  assert.equal(trimTrailingSpaces('text   '), 'text');
  assert.equal(trimTrailingSpaces('\x1b[32mtext   \x1b[0m\x1b[39m'), '\x1b[32mtext\x1b[0m\x1b[39m');
  assert.equal(
    trimTrailingSpaces('a  b  \x1b[0m  \x1b[K'),
    'a  b  \x1b[0m\x1b[K',
    'only the run directly before the final sequences',
  );
  assert.equal(trimTrailingSpaces('keep \x1b[0 q'), 'keep\x1b[0 q', 'a space inside a sequence is not padding');
  for (const untouched of [
    '',
    '\x1b[0m',
    'no padding',
    '  leading',
    'tail \x1b]0;title',
    'broken \x1b[',
    'x \x1b[31mred',
  ]) {
    assert.equal(trimTrailingSpaces(untouched), reference(untouched), JSON.stringify(untouched));
  }
  let seed = 1;
  const pick = (n: number): number => {
    seed = (seed * 1103515245 + 12345) & 0x7fffffff;
    return seed % n;
  };
  const parts = [' ', '  ', 'x', '한', '\x1b[0m', '\x1b[38;5;120m', '\x1b[K', '\x1b[', '\x1b', '\x1b[0 q', '-'];
  for (let i = 0; i < 4000; i++) {
    const line = Array.from({ length: pick(9) }, () => parts[pick(parts.length)]).join('');
    assert.equal(trimTrailingSpaces(line), reference(line), JSON.stringify(line));
  }
  // A wide right-aligned row: quadratic for the regex (seconds), instant here.
  const wide = 'left' + ' '.repeat(400_000) + 'right' + ' '.repeat(400_000) + '\x1b[0m';
  const started = performance.now();
  assert.equal(trimTrailingSpaces(wide), 'left' + ' '.repeat(400_000) + 'right\x1b[0m');
  assert(performance.now() - started < 200, 'trimming must stay linear');
});

test('IME text waits at the caret exactly until the cells it occupies have been echoed', () => {
  assert.deepEqual(
    ['a', ' ', '~', 'é', '한', 'ㄱ', '漢', 'あ', '！', '🙂'].map(cellWidth),
    [1, 1, 1, 1, 2, 2, 2, 2, 2, 2],
  );
  assert.deepEqual(graphemes('한e\u0301👍🏽'), ['한', 'e\u0301', '👍🏽']);
  const at = (x: number, y = 5): { x: number; y: number } => ({ x, y });
  assert.equal(awaitingEcho('한글', at(2), at(2)), '한글', 'a frame without caret movement echoed nothing');
  assert.equal(awaitingEcho('한글', at(2), at(4)), '글', 'two cells: one Hangul syllable');
  assert.equal(awaitingEcho('한글 a', at(2), at(7)), 'a');
  assert.equal(awaitingEcho('한글', at(2), at(6)), '');
  assert.equal(awaitingEcho('한글', at(2), at(40)), '', 'more than was pending');
  assert.equal(awaitingEcho('ab한', at(10), at(11)), 'b한');
  // Not attributable to the echo: the caret wrapped, moved back, or is unknown.
  assert.equal(awaitingEcho('한글', at(2), at(0, 6)), '');
  assert.equal(awaitingEcho('한글', at(8), at(2)), '');
  assert.equal(awaitingEcho('한글', undefined, at(4)), '');
  assert.equal(awaitingEcho('한글', at(2), undefined), '');
  assert.equal(awaitingEcho('', at(2), at(9)), '');
});

test('transport and newer emoji consume two cells before the next pending character', () => {
  for (const emoji of ['🚀', '🫠']) {
    assert.equal(awaitingEcho(emoji + '한', { x: 0, y: 0 }, { x: 2, y: 0 }), '한');
  }
});
import { textLinks } from '../web/src/links';
import { resolvePreeditLayout, scanLinkRow } from '../web/src/terminal-render';

test('preedit keeps text in order when the first pending glyph needs the next row', () => {
  const layout = resolvePreeditLayout('한', 'a', { x: 9, y: 0 }, { cols: 10, rows: 2 });
  assert.equal(layout.y, 1);
  assert.deepEqual(
    layout.cells.map((c) => c.text),
    ['한', 'a'],
  );
});

test('a supplementary CJK character at the wrap boundary survives in a clickable path', () => {
  const cell = (text: string, width = 1) => ({
    codepoint: text.codePointAt(0) ?? 0,
    width,
    flags: 0,
    hyperlink_id: 0,
    grapheme_len: 0,
    fg_r: 0,
    fg_g: 0,
    fg_b: 0,
    bg_r: 0,
    bg_g: 0,
    bg_b: 0,
  });
  const cells = [cell('a'), cell('/'), cell('𠀀', 2), cell('', 0), cell('.'), cell('t'), cell('s'), cell(' ')];
  const rows = [0, 1].map((row) => scanLinkRow(cells, row, 4).screenRow);
  assert.deepEqual(textLinks(rows, 4), [
    {
      kind: 'file',
      source: true,
      url: 'a/𠀀.ts',
      spans: [
        { row: 0, from: 0, to: 4 },
        { row: 1, from: 0, to: 3 },
      ],
    },
  ]);
});
