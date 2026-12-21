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
const echoes = ['Waiting for earlier messages…', 'Saving draft…', 'Waiting for earlier messages…', 'Saving draft…', 'Receipt unknown', 'Receipt unknown', 'Sending…', 'Sending…', 'Saved', 'Saved', 'Saved', 'Saved', 'Saved', 'Saved', 'Saved', 'Saved', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', ''] as const;
export function echo(observed: boolean, committed: boolean, pending: boolean, active: boolean, saving: boolean) {
  return echoes[Number(observed) * 16 + Number(committed) * 8 + Number(pending) * 4 + Number(active) * 2 + Number(saving)]!;
}
export function recover(pending: boolean, localText: boolean, mounted: boolean): boolean {
  return [false, false, true, false, true, true, true, true][Number(pending) * 4 + Number(localText) * 2 + Number(mounted)]!;
}
export function received(first: boolean, current: boolean, discuss: boolean): boolean {
  return [false, false, false, false, false, false, false, true][Number(first) * 4 + Number(current) * 2 + Number(discuss)]!;
}
/** Whether this page reads the first view: a phone at the root, nothing written or saved, nothing asked. */
export function firstRead(narrow: boolean, root: boolean, written: boolean, saved: boolean, asked: boolean): boolean {
  return [false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, true, false, false, false, false, false, false, false][Number(narrow) * 16 + Number(root) * 8 + Number(written) * 4 + Number(saved) * 2 + Number(asked)]!;
}
/** Whether an arrived state is drawn; a late first view never replaces a full board. */
export function takes(gotFirst: boolean, stillFirst: boolean, shownFull: boolean): boolean {
  return [true, true, true, true, false, false, true, false][Number(gotFirst) * 4 + Number(stillFirst) * 2 + Number(shownFull)]!;
}
/** Whether the full board is read at once after a first read ends. */
export function again(gotFirst: boolean, stillFirst: boolean): boolean {
  return [false, false, true, false][Number(gotFirst) * 2 + Number(stillFirst)]!;
}
/** Whether a full board answer replaces the drafts shown: only when no local draft change crossed it. */
export function takesDrafts(current: boolean, unchanged: boolean): boolean {
  return [false, false, true, false][Number(current) * 2 + Number(unchanged)]!;
}
/** Whether its tag is kept for the next read; never when its drafts were skipped. */
export function keepsTag(current: boolean): boolean {
  return [false, true][Number(current)]!;
}
/** Whether the full board is read again at once; exactly when its drafts were skipped. */
export function readsAgain(current: boolean): boolean {
  return [true, false][Number(current)]!;
}
export const outcomeHandledKinds = ["answered", "declined", "resolved", "work", "other"] as const;
export function outcomeHandled(kind: string, current: boolean, present: boolean, taskFinished: boolean, reasoned: boolean): boolean {
  const index = (outcomeHandledKinds as readonly string[]).indexOf(kind);
  if (index < 0) return false;
  return [false, false, false, false, false, false, false, false, false, false, false, false, true, true, true, true, false, false, false, false, false, false, false, false, false, false, false, false, false, true, false, true, false, false, false, false, false, false, false, false, false, false, false, false, false, true, false, true, false, false, false, false, false, false, false, false, false, false, false, false, false, false, true, true, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false][index * 16 + Number(current) * 8 + Number(present) * 4 + Number(taskFinished) * 2 + Number(reasoned)]!;
}
export const receiptTimeoutMs = 15000;
export const draftLimit = 200;
