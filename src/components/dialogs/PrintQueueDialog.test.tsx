import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LibraryModel } from "../../hooks/useLibrary";
import { PrintQueueDialog } from "./PrintQueueDialog";

const getPrintQueueBoard = vi.fn();
const setPrintStatus = vi.fn();

vi.mock("../../api", () => ({
  api: {
    getPrintQueueBoard: () => getPrintQueueBoard(),
    setPrintStatus: (fileId: number, status: string) => setPrintStatus(fileId, status),
  },
}));

const BOARD = {
  want: [{ id: 1, sortName: "hook", printStatus: "want", printCount: 0 }],
  queued: [{ id: 2, sortName: "clip", printStatus: "queued", printCount: 0 }],
  printing: [{ id: 3, sortName: "bracket", printStatus: "printing", printCount: 0 }],
  printed: [{ id: 4, sortName: "base", printStatus: "printed", printCount: 1 }],
  failed: [{ id: 5, sortName: "gear", printStatus: "failed", printCount: 0 }],
};

beforeEach(() => {
  getPrintQueueBoard.mockResolvedValue(BOARD);
  setPrintStatus.mockResolvedValue(undefined);
  Object.defineProperty(document, "elementFromPoint", {
    configurable: true,
    value: () => null,
  });
});

afterEach(() => {
  cleanup();
  getPrintQueueBoard.mockReset();
  setPrintStatus.mockReset();
});

function app(open = true, thumbNonce = 0) {
  const setPrintQueueOpen = vi.fn();
  const refreshLists = vi.fn(async () => undefined);
  const setError = vi.fn();
  const model = {
    printQueueOpen: open,
    setPrintQueueOpen,
    refreshLists,
    setError,
    thumbNonce,
  } as unknown as LibraryModel;
  return { model, setPrintQueueOpen, refreshLists, setError };
}

function dragCardTo(
  cardLabel: string,
  dropElement: Element,
  pointerId = 1,
) {
  const card = screen.getByText(cardLabel).closest(".print-queue-card");
  expect(card).toBeTruthy();
  Object.defineProperty(document, "elementFromPoint", {
    configurable: true,
    value: () => dropElement,
  });
  fireEvent.pointerDown(card!, { button: 0, pointerId, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(window, { pointerId, clientX: 20, clientY: 10, buttons: 1 });
  fireEvent.pointerUp(window, { pointerId, clientX: 20, clientY: 10 });
}

describe("PrintQueueDialog", () => {
  it("renders nothing while the board is closed", () => {
    const { model } = app(false);
    const { container } = render(<PrintQueueDialog app={model} />);
    expect(container.textContent).toBe("");
    expect(getPrintQueueBoard).not.toHaveBeenCalled();
  });

  it("starts a print from want and moves a card with pointer drag", async () => {
    const { model, refreshLists } = app();
    render(<PrintQueueDialog app={model} />);
    expect(await screen.findByText("hook")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Start print clip" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Start print bracket" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Start print hook" }));
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(1, "printing"));
    const printingColumn = screen.getByRole("group", { name: "Printing" });
    dragCardTo("clip", printingColumn);
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(2, "printing"));
    expect(refreshLists).toHaveBeenCalled();
  });

  it("calls setPrintStatus when pointer drag ends on a different column", async () => {
    const { model, refreshLists } = app();
    render(<PrintQueueDialog app={model} />);
    await screen.findByText("hook");
    const failedColumn = screen.getByRole("group", { name: "Failed" });
    dragCardTo("hook", failedColumn, 2);
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(1, "failed"));
    expect(refreshLists).toHaveBeenCalled();
  });

  it("does not call setPrintStatus when dropping on the same column", async () => {
    const { model } = app();
    render(<PrintQueueDialog app={model} />);
    await screen.findByText("clip");
    setPrintStatus.mockClear();
    const queuedColumn = screen.getByRole("group", { name: "Queued" });
    dragCardTo("clip", queuedColumn, 3);
    await waitFor(() => expect(setPrintStatus).not.toHaveBeenCalled());
  });

  it("does not call setPrintStatus when dropping outside queue columns", async () => {
    const { model } = app();
    render(<PrintQueueDialog app={model} />);
    await screen.findByText("hook");
    setPrintStatus.mockClear();
    dragCardTo("hook", document.body, 4);
    await waitFor(() => expect(setPrintStatus).not.toHaveBeenCalled());
  });

  it("starts print from the button without starting a pointer drag", async () => {
    const { model } = app();
    render(<PrintQueueDialog app={model} />);
    const button = await screen.findByRole("button", { name: "Start print hook" });
    fireEvent.pointerDown(button, { button: 0, pointerId: 5, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 5, clientX: 80, clientY: 80, buttons: 1 });
    fireEvent.pointerUp(window, { pointerId: 5, clientX: 80, clientY: 80 });
    expect(setPrintStatus).not.toHaveBeenCalled();
    fireEvent.click(button);
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(1, "printing"));
  });

  it("shows a Remove button on every Kanban card in each column", async () => {
    const { model } = app();
    render(<PrintQueueDialog app={model} />);
    expect(await screen.findByText("hook")).toBeTruthy();
    const cards = [
      ["Want", "hook"],
      ["Queued", "clip"],
      ["Printing", "bracket"],
      ["Printed", "base"],
      ["Failed", "gear"],
    ] as const;
    for (const [column, name] of cards) {
      const remove = screen.getByRole("button", { name: `Remove ${name} from board` });
      expect(screen.getByRole("group", { name: column }).contains(remove)).toBe(true);
      expect(remove.getAttribute("title")).toBe("Remove from board");
      expect(remove.getAttribute("type")).toBe("button");
      expect(remove.textContent).toBe("×");
    }
    expect(screen.getByRole("button", { name: "Start print hook" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Start print clip" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Start print bracket" })).toBeNull();
  });

  it("removes a card from the board via unprinted without starting a pointer drag", async () => {
    const { model, refreshLists } = app();
    render(<PrintQueueDialog app={model} />);
    const remove = await screen.findByRole("button", { name: "Remove hook from board" });
    fireEvent.pointerDown(remove, { button: 0, pointerId: 13, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 13, clientX: 80, clientY: 80, buttons: 1 });
    fireEvent.pointerUp(window, { pointerId: 13, clientX: 80, clientY: 80 });
    expect(setPrintStatus).not.toHaveBeenCalled();
    getPrintQueueBoard.mockClear();
    fireEvent.click(remove);
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(1, "unprinted"));
    await waitFor(() => expect(getPrintQueueBoard).toHaveBeenCalled());
    expect(refreshLists).toHaveBeenCalled();
  });

  it("removes a printed card and keeps Start print working after keyboard focus", async () => {
    const { model, refreshLists } = app();
    render(<PrintQueueDialog app={model} />);
    const removePrinted = await screen.findByRole("button", { name: "Remove base from board" });
    removePrinted.focus();
    expect(document.activeElement).toBe(removePrinted);
    fireEvent.click(removePrinted);
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(4, "unprinted"));
    expect(refreshLists).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Start print hook" }));
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(1, "printing"));
  });

  it("cancels pointer drag on pointercancel and Escape without moving the card", async () => {
    const { model } = app();
    render(<PrintQueueDialog app={model} />);
    await screen.findByText("hook");
    const card = screen.getByText("hook").closest(".print-queue-card")!;
    const failedColumn = screen.getByRole("group", { name: "Failed" });
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: () => failedColumn,
    });
    fireEvent.pointerDown(card, { button: 0, pointerId: 6, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 6, clientX: 20, clientY: 0, buttons: 1 });
    setPrintStatus.mockClear();
    fireEvent.pointerCancel(window, { pointerId: 6, clientX: 20, clientY: 0 });
    fireEvent.pointerUp(window, { pointerId: 6, clientX: 20, clientY: 0 });
    expect(setPrintStatus).not.toHaveBeenCalled();

    fireEvent.pointerDown(card, { button: 0, pointerId: 7, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 7, clientX: 20, clientY: 0, buttons: 1 });
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.pointerUp(window, { pointerId: 7, clientX: 20, clientY: 0 });
    expect(setPrintStatus).not.toHaveBeenCalled();
  });

  it("QueueCard is not HTML5-draggable and ignores non-primary presses and short moves", async () => {
    const { model } = app();
    render(<PrintQueueDialog app={model} />);
    await screen.findByText("hook");
    const card = screen.getByText("hook").closest(".print-queue-card")!;
    expect(card.getAttribute("draggable")).toBe("false");
    const dragStart = fireEvent.dragStart(card);
    expect(dragStart).toBe(false);
    const failedColumn = screen.getByRole("group", { name: "Failed" });
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: () => failedColumn,
    });
    setPrintStatus.mockClear();
    fireEvent.pointerDown(card, { button: 2, pointerId: 8, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 8, clientX: 40, clientY: 0, buttons: 2 });
    fireEvent.pointerUp(window, { pointerId: 8, clientX: 40, clientY: 0 });
    fireEvent.pointerDown(card, { button: 0, pointerId: 9, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 9, clientX: 2, clientY: 0, buttons: 1 });
    fireEvent.pointerUp(window, { pointerId: 9, clientX: 2, clientY: 0 });
    expect(setPrintStatus).not.toHaveBeenCalled();
  });

  it("highlights the hovered column and shows a drag ghost while moving", async () => {
    const { model } = app();
    render(<PrintQueueDialog app={model} />);
    await screen.findByText("hook");
    const card = screen.getByText("hook").closest(".print-queue-card")!;
    const failedColumn = screen.getByRole("group", { name: "Failed" });
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: () => failedColumn,
    });
    fireEvent.pointerDown(card, { button: 0, pointerId: 10, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 10, clientX: 20, clientY: 0, buttons: 1 });
    fireEvent.pointerMove(window, { pointerId: 10, clientX: 28, clientY: 4, buttons: 1 });
    expect(failedColumn.className).toContain("is-drop-target");
    expect(card.className).toContain("is-dragging");
    expect(document.querySelector(".print-queue-drag-ghost")?.textContent).toBe("hook");
    fireEvent.keyDown(window, { key: "Shift" });
    fireEvent.pointerUp(window, { pointerId: 10, clientX: 20, clientY: 0 });
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(1, "failed"));
  });

  it("ignores stray pointer moves, mismatched pointers, and Escape when idle", async () => {
    const { model } = app();
    render(<PrintQueueDialog app={model} />);
    await screen.findByText("hook");
    const card = screen.getByText("hook").closest(".print-queue-card")!;
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: () => null,
    });
    fireEvent.pointerMove(window, { pointerId: 12, clientX: 40, clientY: 0, buttons: 1 });
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.pointerDown(card, { button: 0, pointerId: 12, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 99, clientX: 40, clientY: 0, buttons: 1 });
    expect(document.querySelector(".print-queue-drag-ghost")).toBeNull();
    fireEvent.pointerUp(window, { pointerId: 12, clientX: 0, clientY: 0 });
    expect(setPrintStatus).not.toHaveBeenCalled();
  });

  it("ignores a board load that finishes after the dialog closes", async () => {
    let resolveBoard: (value: typeof BOARD) => void = () => undefined;
    getPrintQueueBoard.mockReturnValue(new Promise((resolve) => {
      resolveBoard = resolve;
    }));
    const first = app();
    const view = render(<PrintQueueDialog app={first.model} />);
    view.rerender(<PrintQueueDialog app={{ ...first.model, printQueueOpen: false }} />);
    resolveBoard(BOARD);
    await waitFor(() => expect(screen.queryByText("hook")).toBeNull());

    let rejectBoard: (reason: Error) => void = () => undefined;
    const lateFailure = new Promise((_, reject) => {
      rejectBoard = reject;
    });
    getPrintQueueBoard.mockReturnValue(lateFailure);
    const second = app();
    const failed = render(<PrintQueueDialog app={second.model} />);
    failed.rerender(<PrintQueueDialog app={{ ...second.model, printQueueOpen: false }} />);
    rejectBoard(new Error("late failure"));
    await lateFailure.catch(() => undefined);
    expect(second.setError).not.toHaveBeenCalled();
  });

  it("does not move a card after the dialog closes mid-drag", async () => {
    const first = app();
    const view = render(<PrintQueueDialog app={first.model} />);
    await screen.findByText("hook");
    const card = screen.getByText("hook").closest(".print-queue-card")!;
    const failedColumn = screen.getByRole("group", { name: "Failed" });
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: () => failedColumn,
    });
    fireEvent.pointerDown(card, { button: 0, pointerId: 11, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 11, clientX: 20, clientY: 0, buttons: 1 });
    view.rerender(<PrintQueueDialog app={{ ...first.model, printQueueOpen: false }} />);
    setPrintStatus.mockClear();
    fireEvent.pointerUp(window, { pointerId: 11, clientX: 20, clientY: 0 });
    expect(setPrintStatus).not.toHaveBeenCalled();
  });

  it("reloads the board when the catalog refresh nonce changes", async () => {
    const first = app(true, 0);
    const view = render(<PrintQueueDialog app={first.model} />);
    expect(await screen.findByText("hook")).toBeTruthy();
    expect(getPrintQueueBoard).toHaveBeenCalledTimes(1);
    getPrintQueueBoard.mockResolvedValue({
      ...BOARD,
      want: [],
      printing: [
        { id: 1, sortName: "hook", printStatus: "printing", printCount: 0 },
        { id: 3, sortName: "bracket", printStatus: "printing", printCount: 0 },
      ],
    });
    view.rerender(
      <PrintQueueDialog
        app={{ ...first.model, thumbNonce: 1 }}
      />,
    );
    await waitFor(() => expect(getPrintQueueBoard).toHaveBeenCalledTimes(2));
    expect(await screen.findByRole("button", { name: "Start print clip" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Start print hook" })).toBeNull();
  });

  it("surfaces board load failures", async () => {
    getPrintQueueBoard.mockRejectedValue(new Error("board failed"));
    const { model, setError } = app();
    render(<PrintQueueDialog app={model} />);
    await waitFor(() => expect(setError).toHaveBeenCalledWith("Error: board failed"));
  });

  it("closes the board and reports a failed status move", async () => {
    const { model, setPrintQueueOpen, setError } = app();
    render(<PrintQueueDialog app={model} />);
    expect(await screen.findByText("hook")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(setPrintQueueOpen).toHaveBeenCalledWith(false);
    setPrintStatus.mockRejectedValueOnce(new Error("move failed"));
    fireEvent.click(screen.getByRole("button", { name: "Start print hook" }));
    await waitFor(() => expect(setError).toHaveBeenCalledWith("Error: move failed"));
  });
});