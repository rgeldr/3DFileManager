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

function dragTransfer() {
  const store: Record<string, string> = {};
  return {
    setData: (type: string, value: string) => {
      store[type] = value;
    },
    getData: (type: string) => store[type] ?? "",
  };
}

describe("PrintQueueDialog", () => {
  it("renders nothing while the board is closed", () => {
    const { model } = app(false);
    const { container } = render(<PrintQueueDialog app={model} />);
    expect(container.textContent).toBe("");
    expect(getPrintQueueBoard).not.toHaveBeenCalled();
  });

  it("starts a print from want and moves a dropped card", async () => {
    const { model, refreshLists } = app();
    render(<PrintQueueDialog app={model} />);
    expect(await screen.findByText("hook")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Start print clip" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Start print bracket" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Start print hook" }));
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(1, "printing"));
    const card = screen.getByText("clip").closest(".print-queue-card");
    expect(card).toBeTruthy();
    const column = screen.getByRole("group", { name: "Printing" });
    const transfer = dragTransfer();
    fireEvent.dragStart(card!, { dataTransfer: transfer });
    fireEvent.drop(column, { dataTransfer: transfer });
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledWith(2, "printing"));
    expect(refreshLists).toHaveBeenCalled();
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
