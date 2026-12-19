import { waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import {
  downloadDeleteLabels,
  downloadsSelectionAfterRefresh,
  runDownloadsRecycle,
} from "./downloadsDelete";

const recycleDownloadPaths = vi.fn();

vi.mock("../api", () => ({
  api: {
    recycleDownloadPaths: (...args: unknown[]) => recycleDownloadPaths(...args),
  },
}));

describe("downloadDeleteLabels", () => {
  it("names a single path by its file name", () => {
    expect(downloadDeleteLabels(["C:\\Users\\me\\Downloads\\boat.stl"]).title).toBe('Deleting "boat.stl"...');
  });

  it("uses a count for multiple paths", () => {
    expect(downloadDeleteLabels(["a.stl", "b.zip"]).title).toBe("Deleting 2 files...");
  });
});

describe("downloadsSelectionAfterRefresh", () => {
  it("drops recycled paths and keeps rows that are still listed", () => {
    const next = downloadsSelectionAfterRefresh(
      ["C:\\keep.stl", "C:\\gone.stl"],
      {
        status: "ok",
        truncated: false,
        rows: [
          {
            name: "keep.stl",
            relativeDir: "",
            ext: "stl",
            sizeBytes: 1,
            mtime: 1,
            absolutePath: "C:\\keep.stl",
          },
        ],
      },
    );
    expect(next).toEqual(["C:\\keep.stl"]);
  });
});

describe("runDownloadsRecycle", () => {
  it("recycles the full selection and refreshes", async () => {
    recycleDownloadPaths.mockResolvedValue({ failed: [], cancelled: false });
    const runDiskOp = vi.fn(async (opts: {
      run: () => Promise<{ cancelled: boolean }>;
      after?: () => Promise<void> | void;
    }) => {
      await opts.run();
      await opts.after?.();
    }) as never;
    const refreshDownloads = vi.fn(async () => ({
      status: "ok" as const,
      truncated: false,
      rows: [],
    }));
    const setDownloadsSelected = vi.fn();
    runDownloadsRecycle({
      paths: ["C:\\a.stl", "C:\\b.zip"],
      runDiskOp,
      refreshDownloads,
      setDownloadsSelected,
      setError: vi.fn(),
    });
    await waitFor(() => expect(recycleDownloadPaths).toHaveBeenCalledWith(["C:\\a.stl", "C:\\b.zip"]));
    await waitFor(() => expect(refreshDownloads).toHaveBeenCalled());
    await waitFor(() => expect(setDownloadsSelected).toHaveBeenCalled());
  });
});