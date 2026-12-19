import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { LibraryModel } from "../../hooks/useLibrary";
import { localInputValue, PrintLogDialog } from "./PrintLogDialog";

const logPrintEvent = vi.fn();

vi.mock("../../api", () => ({
  api: {
    logPrintEvent: (args: unknown) => logPrintEvent(args),
  },
}));

afterEach(() => {
  cleanup();
  logPrintEvent.mockReset();
  logPrintEvent.mockResolvedValue(1);
});

function app() {
  const setPrintLogTarget = vi.fn();
  const refreshLists = vi.fn(async () => undefined);
  const setError = vi.fn();
  const model = {
    printLogTarget: { fileIds: [4, 5], name: "2 selected files" },
    setPrintLogTarget,
    refreshLists,
    setError,
  } as unknown as LibraryModel;
  return { model, setPrintLogTarget, refreshLists, setError };
}

describe("PrintLogDialog", () => {
  it("formats a datetime-local value for the When field", () => {
    expect(localInputValue(new Date(2026, 0, 2, 3, 4))).toBe("2026-01-02T03:04");
  });

  it("logs a print for every selected file", async () => {
    const { model, setPrintLogTarget, refreshLists } = app();
    render(<PrintLogDialog app={model} />);
    fireEvent.change(screen.getByLabelText("Material"), { target: { value: "PLA" } });
    fireEvent.change(screen.getByLabelText("Printer"), { target: { value: "A1" } });
    fireEvent.change(screen.getByLabelText("Duration (seconds)"), { target: { value: "90" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(logPrintEvent).toHaveBeenCalledTimes(2));
    expect(logPrintEvent.mock.calls[0][0]).toMatchObject({
      fileId: 4,
      outcome: "printed",
      quantity: 1,
      material: "PLA",
      printer: "A1",
      durationSecs: 90,
    });
    expect(setPrintLogTarget).toHaveBeenCalledWith(null);
    expect(refreshLists).toHaveBeenCalled();
  });
});
