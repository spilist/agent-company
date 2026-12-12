export function keyboardSurface(node: HTMLElement) {
  const suppress = (event: Event) => event.preventDefault();
  node.addEventListener('touchstart', suppress, { passive: false });
  node.addEventListener('contextmenu', suppress);
  return () => {
    node.removeEventListener('touchstart', suppress);
    node.removeEventListener('contextmenu', suppress);
  };
}
