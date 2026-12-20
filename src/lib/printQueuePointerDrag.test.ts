import { describe, expect, it } from "vitest";
import {
  PRINT_QUEUE_DRAG_SLOP_PX,
  isPrintQueueInteractivePointerTarget,
  pointerPastPrintQueueDragSlop,
  queueColumnStatusAtPoint,
} from "./printQueuePointerDrag";

describe("printQueuePointerDrag", () => {
  it("uses a 4px drag slop", () => {
    expect(PRINT_QUEUE_DRAG_SLOP_PX).toBe(4);
    expect(pointerPastPrintQueueDragSlop(0, 0, 3, 0)).toBe(false);
    expect(pointerPastPrintQueueDragSlop(0, 0, 4, 0)).toBe(true);
  });

  it("ignores pointer downs that start on interactive controls", () => {
    const button = document.createElement("button");
    const card = document.createElement("div");
    card.append(button);
    document.body.append(card);
    expect(isPrintQueueInteractivePointerTarget(button)).toBe(true);
    expect(isPrintQueueInteractivePointerTarget(card)).toBe(false);
    expect(isPrintQueueInteractivePointerTarget(null)).toBe(false);
    card.remove();
  });

  it("resolves queue column status from a point", () => {
    const column = document.createElement("div");
    column.setAttribute("data-queue-column", "printing");
    const inner = document.createElement("span");
    column.append(inner);
    document.body.append(column);
    const status = queueColumnStatusAtPoint(1, 1, () => inner);
    expect(status).toBe("printing");
    expect(queueColumnStatusAtPoint(1, 1, () => null)).toBeNull();
    expect(queueColumnStatusAtPoint(1, 1, () => document.body)).toBeNull();
    column.remove();
  });
});