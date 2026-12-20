/** Movement required before a print-queue card press becomes a drag. */
export const PRINT_QUEUE_DRAG_SLOP_PX = 4;

export function pointerPastPrintQueueDragSlop(startX: number, startY: number, x: number, y: number): boolean {
  const dx = x - startX;
  const dy = y - startY;
  return dx * dx + dy * dy >= PRINT_QUEUE_DRAG_SLOP_PX * PRINT_QUEUE_DRAG_SLOP_PX;
}

export function isPrintQueueInteractivePointerTarget(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest("button, a, input, select, textarea") != null;
}

export function queueColumnStatusAtPoint(
  clientX: number,
  clientY: number,
  elementFromPoint: (x: number, y: number) => Element | null,
): string | null {
  const element = elementFromPoint(clientX, clientY);
  const column = element?.closest("[data-queue-column]");
  return column?.getAttribute("data-queue-column") ?? null;
}