// Generated from journal/spec/Compose.lean.
export function recent(own: boolean, alreadyShown: boolean): boolean {
  return [false, false, true, false][Number(own) * 2 + Number(alreadyShown)]!;
}
export const keyActions = ['nothing', 'nothing', 'nothing', 'nothing', 'nothing', 'nothing', 'nothing', 'nothing', 'nothing', 'nothing', 'nothing', 'nothing', 'write', 'nothing', 'send', 'nothing'] as const;
export type KeyAction = typeof keyActions[number];
/** What a key press in a text input asks for: `enter` is the Enter key, `modifier` Ctrl or ⌘. */
export function keyAction(enter: boolean, modifier: boolean, shift: boolean, composing: boolean): KeyAction {
  return keyActions[Number(enter) * 8 + Number(modifier) * 4 + Number(shift) * 2 + Number(composing)]!;
}
export const amendings = ['accepted', 'unchanged', 'blank', 'blank', 'answer', 'answer', 'answer', 'answer'] as const;
export type Amending = typeof amendings[number];
/** Whether a sent message takes a new text: never an answer, a blank text or the text it has. */
export function amending(answer: boolean, blank: boolean, unchanged: boolean): Amending {
  return amendings[Number(answer) * 4 + Number(blank) * 2 + Number(unchanged)]!;
}
const echoes = ['Receipt unknown', 'Sending…', 'Saved', 'Saved', '', '', '', ''] as const;
export function echo(observed: boolean, committed: boolean, active: boolean) {
  return echoes[Number(observed) * 4 + Number(committed) * 2 + Number(active)]!;
}
export const receiptTimeoutMs = 15000;
export const draftLimit = 200;
