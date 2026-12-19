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
    expect(downloadDeleteLabels(["C:\\Users\\me\\Downloads\\boat.stl"])).toEqual({
      title: 'Deleting "boat.stl"...',
      success: 'Deleted "boat.stl"',
    });
  });

  it("uses a count for multiple paths", () => {
    expect(downloadDeleteLabels(["a.stl", "b.zip"])).toEqual({
      title: "Deleting 2 files...",
      success: "Deleted 2 files",
    });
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

  it("keeps the previous selection when the refreshed list is not ok", () => {
    expect(downloadsSelectionAfterRefresh(["C:\\keep.stl"], { status: "missing" })).toEqual(["C:\\keep.stl"]);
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

  it("reports partial failures and still refreshes", async () => {
    recycleDownloadPaths.mockResolvedValue({ failed: ["C:\\b.zip: denied"], cancelled: false });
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
      rows: [
        {
          name: "b.zip",
          relativeDir: "",
          ext: "zip",
          sizeBytes: 1,
          mtime: 1,
          absolutePath: "C:\\b.zip",
        },
      ],
    }));
    const setDownloadsSelected = vi.fn();
    const setError = vi.fn();
    runDownloadsRecycle({
      paths: ["C:\\a.stl", "C:\\b.zip"],
      runDiskOp,
      refreshDownloads,
      setDownloadsSelected,
      setError,
    });
    await waitFor(() => expect(setError).toHaveBeenCalledWith("C:\\b.zip: denied"));
    await waitFor(() => expect(refreshDownloads).toHaveBeenCalled());
    await waitFor(() => expect(setDownloadsSelected).toHaveBeenCalled());
    const updater = setDownloadsSelected.mock.calls[0][0] as (previous: string[]) => string[];
    expect(updater(["C:\\a.stl", "C:\\b.zip"])).toEqual(["C:\\b.zip"]);
  });

  it("does not set an error when the recycle is cancelled", async () => {
    recycleDownloadPaths.mockResolvedValue({ failed: ["C:\\a.stl: cancelled"], cancelled: true });
    const runDiskOp = vi.fn(async (opts: {
      run: () => Promise<{ cancelled: boolean }>;
      after?: () => Promise<void> | void;
    }) => {
      await opts.run();
      await opts.after?.();
    }) as never;
    const setError = vi.fn();
    runDownloadsRecycle({
      paths: ["C:\\a.stl"],
      runDiskOp,
      refreshDownloads: vi.fn(async () => ({ status: "ok" as const, truncated: false, rows: [] })),
      setDownloadsSelected: vi.fn(),
      setError,
    });
    await waitFor(() => expect(recycleDownloadPaths).toHaveBeenCalled());
    expect(setError).not.toHaveBeenCalled();
  });

  it("does nothing when the selection is empty", () => {
    const runDiskOp = vi.fn();
    runDownloadsRecycle({
      paths: [],
      runDiskOp: runDiskOp as never,
      refreshDownloads: vi.fn(async () => ({ status: "unset" as const })),
      setDownloadsSelected: vi.fn(),
      setError: vi.fn(),
    });
    expect(runDiskOp).not.toHaveBeenCalled();
  });
});
