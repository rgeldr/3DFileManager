/** True when a context-menu target is grid whitespace (not a file, folder, or header control). */
export function isGridBackgroundContextTarget(target: EventTarget | null, root: Element): boolean {
  if (!(target instanceof Element) || !root.contains(target)) return false;
  return target.closest("button, [data-file-id], [data-folder-id], [data-sort-header]") == null;
}