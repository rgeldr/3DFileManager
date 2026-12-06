const OWNED_BY_ANOTHER_MENU =
  "[data-file-id], [data-folder-id], [data-sort-header], input, textarea, select, [contenteditable='true']";

function elementFromEventTarget(target: EventTarget | null): Element | null {
  if (target instanceof Element) return target;
  if (target instanceof Node) return target.parentElement;
  return null;
}

/** Right-click landed on the scroll root's scrollbar, not the content box. */
export function isGridScrollbarPoint(
  root: HTMLElement,
  point: { clientX: number; clientY: number },
): boolean {
  const bounds = root.getBoundingClientRect();
  const right = bounds.left + root.clientLeft + root.clientWidth;
  const bottom = bounds.top + root.clientTop + root.clientHeight;
  return point.clientX >= right || point.clientY >= bottom;
}

/** True when a context-menu target is grid whitespace (not a file, folder, header, or editor). */
export function isGridBackgroundContextTarget(
  target: EventTarget | null,
  root: Element,
  point?: { clientX: number; clientY: number },
): boolean {
  const element = elementFromEventTarget(target);
  if (!element || !root.contains(element)) return false;
  if (element.closest(OWNED_BY_ANOTHER_MENU)) return false;
  if (point && root instanceof HTMLElement && isGridScrollbarPoint(root, point)) return false;
  return true;
}