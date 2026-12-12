import assert from 'node:assert/strict';
import { test } from 'node:test';
import { boardLink, listUnderTerminal } from '../web/src/route';

const board = 'https://board.example/agent-company/';

test('the board item returns to the page it was opened from only under the board address', () => {
  const from = (address: string): string => '?file=%2Ftmp%2Fa&from=' + encodeURIComponent(address);
  assert.equal(boardLink('', from(board)), null);
  const postIt = board + 'main/thread-1/';
  assert.deepEqual(boardLink(board, from(postIt)), { href: postIt, returns: true });
  for (const elsewhere of [
    '',
    'https://evil.example/agent-company/',
    'https://board.example.evil.example/agent-company/',
    'https://board.example/other/',
    board + '../other/path?x=1',
    board + '%2e%2e/%2E%2E/elsewhere',
    board.replace('https://', 'https:\\\\') + '../x',
    'https://board.example@evil.example/agent-company/',
    'javascript:alert(1)',
    '/agent-company/main/',
  ]) {
    assert.deepEqual(boardLink(board, from(elsewhere)), { href: board, returns: false }, elsewhere);
  }
  assert.deepEqual(boardLink(board, ''), { href: board, returns: false });
  assert.deepEqual(boardLink(board, from(board + 'main/./a/../thread-1')), {
    href: board + 'main/thread-1',
    returns: true,
  });
});

test('a terminal opened from the board on a narrow screen gets no list entry under it', () => {
  const fromBoard = { href: board, returns: true },
    elsewhere = { href: board, returns: false };
  assert.equal(listUnderTerminal(false, fromBoard, false), false);
  assert.equal(listUnderTerminal(false, elsewhere, false), true);
  assert.equal(listUnderTerminal(false, null, false), true);
  assert.equal(listUnderTerminal(true, null, false), false);
  assert.equal(listUnderTerminal(false, null, true), false);
});
