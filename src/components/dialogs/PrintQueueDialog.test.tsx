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
  printed: [],
  failed: [],
};

beforeEach(() => {
  getPrintQueueBoard.mockResolvedValue(BOARD);
  setPrintStatus.mockResolvedValue(undefined);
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

  it("cancels pointer drag on pointercancel and Escape without moving the card", async () => {
    const { model } = app();
    render(<PrintQueueDialog app={model} />);
    await screen.findByText("hook");
    const card = screen.getByText("hook").closest(".print-queue-card")!;
    fireEvent.pointerDown(card, { button: 0, pointerId: 6, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 6, clientX: 20, clientY: 0, buttons: 1 });
    setPrintStatus.mockClear();
    fireEvent.pointerCancel(window, { pointerId: 6, clientX: 20, clientY: 0 });
    expect(setPrintStatus).not.toHaveBeenCalled();

    fireEvent.pointerDown(card, { button: 0, pointerId: 7, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 7, clientX: 20, clientY: 0, buttons: 1 });
    fireEvent.keyDown(window, { key: "Escape" });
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