import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { LibraryModel } from "../../hooks/useLibrary";
import { PrintStatusDialog } from "./PrintStatusDialog";

const setPrintStatus = vi.fn();

vi.mock("../../api", () => ({
  api: {
    setPrintStatus: (fileId: number, status: string) => setPrintStatus(fileId, status),
  },
}));

afterEach(() => {
  cleanup();
  setPrintStatus.mockReset();
  setPrintStatus.mockResolvedValue(undefined);
});

describe("PrintStatusDialog", () => {
  it("sets the chosen status on the selection", async () => {
    const setPrintStatusTarget = vi.fn();
    const refreshLists = vi.fn(async () => undefined);
    const model = {
      printStatusTarget: { fileIds: [1, 2], name: "2 selected files" },
      setPrintStatusTarget,
      refreshLists,
      setError: vi.fn(),
    } as unknown as LibraryModel;
    render(<PrintStatusDialog app={model} />);
    fireEvent.change(screen.getByLabelText("Status"), { target: { value: "queued" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(setPrintStatus).toHaveBeenCalledTimes(2));
    expect(setPrintStatus).toHaveBeenCalledWith(1, "queued");
    expect(setPrintStatus).toHaveBeenCalledWith(2, "queued");
    expect(setPrintStatusTarget).toHaveBeenCalledWith(null);
  });
});
