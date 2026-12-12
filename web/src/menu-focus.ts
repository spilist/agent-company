// While writing, the board menu must not hand focus to Find and raise the system keyboard.
// A composer counts as editing when its textarea is focused, holds text or composing,
// has an image attached, or its virtual keyboard is open (even when empty).
function editingComposer(): HTMLTextAreaElement | null {
  if (matchMedia('(pointer: coarse)').matches) return null;
  const forms = Array.from(document.querySelectorAll('.composer'));
  // The focused textarea wins; the stage-top composer must not beat a ThreadPane composer the commander is already in.
  for (const form of forms) {
    const ta = form.querySelector<HTMLTextAreaElement>('textarea');
    if (ta && document.activeElement === ta) return ta;
  }
  for (const form of forms) {
    const ta = form.querySelector<HTMLTextAreaElement>('textarea');
    if (!ta) continue;
    if (ta.value.trim() !== '') return ta;
    if (form.querySelector('.thumb')) return ta;
    if (form.querySelector('[role="group"][aria-label="Virtual keyboard"]')) return ta;
  }
  return null;
}

export function restoreMenuFocus(open: boolean, wasOpen: boolean, docked?: HTMLTextAreaElement) {
  const search = document.querySelector<HTMLInputElement>('input[aria-label="Find a conversation"]');
  const editing = docked ?? editingComposer();
  if (open) {
    if (!wasOpen && editing) {
      if (document.activeElement === search) search?.blur();
      editing.focus({ preventScroll: true });
    }
  } else if (wasOpen && editing) {
    const active = document.activeElement;
    // Only return to the composer when focus is still with the menu, search, body,
    // or the composer itself, so a tap on stage content is never yanked back.
    if (active === document.body || active === search || active instanceof HTMLButtonElement || !!active?.closest?.('.composer')) editing.focus({ preventScroll: true });
  }
}
