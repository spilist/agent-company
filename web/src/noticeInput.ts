// Virtual-keyboard input edits the value without a DOM input event, so the notice lifetime listens for this too.
export function noticeInput() {
  window.dispatchEvent(new Event('notice-input'));
}
