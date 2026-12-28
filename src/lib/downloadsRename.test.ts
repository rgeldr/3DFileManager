import { waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { downloadRenameLabels, runDownloadsRename } from "./downloadsRename";

const renameDownloadPath = vi.fn();

vi.mock("../api", () => ({
  api: {
    renameDownloadPath: (...args: unknown[]) => renameDownloadPath(...args),
  },
}));

describe("downloadRenameLabels", () => {
  it("uses the file basename and trimmed typed name", () => {
    expect(downloadRenameLabels("C:\\Users\\me\\Downloads\\boat.stl", "  bow  ")).toEqual({
      title: 'Renaming "boat.stl"...',
      success: 'Renamed "bow"',
    });
  });

  it("falls back to the path and basename when the typed name is blank", () => {
    expect(downloadRenameLabels("boat.stl", "   ")).toEqual({
      title: 'Renaming "boat.stl"...',
      success: 'Renamed "boat.stl"',
    });
  });
});

describe("runDownloadsRename", () => {
  it("refreshes Downloads and replaces the old selection path", async () => {
    renameDownloadPath.mockResolvedValue({
      cancelled: false,
      newPath: "C:\\Users\\me\\Downloads\\bow.stl",
    });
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
          name: "bow.stl",
          relativeDir: "",
          ext: "stl",
          sizeBytes: 1,
          mtime: 1,
          absolutePath: "C:\\Users\\me\\Downloads\\bow.stl",
        },
      ],
    }));
    const setDownloadsSelected = vi.fn();
    runDownloadsRename({
      path: "C:\\Users\\me\\Downloads\\boat.stl",
      typedName: "bow",
      runDiskOp,
      refreshDownloads,
      setDownloadsSelected,
      setError: vi.fn(),
    });
    await waitFor(() =>
      expect(renameDownloadPath).toHaveBeenCalledWith("C:\\Users\\me\\Downloads\\boat.stl", "bow"),
    );
    await waitFor(() => expect(refreshDownloads).toHaveBeenCalled());
    expect(runDiskOp).toHaveBeenCalledWith(expect.objectContaining({ cancellable: false }));
    const updater = setDownloadsSelected.mock.calls[0][0] as (previous: string[]) => string[];
    expect(updater(["C:\\Users\\me\\Downloads\\boat.stl", "C:\\keep.zip"])).toEqual([
      "C:\\Users\\me\\Downloads\\bow.stl",
      "C:\\keep.zip",
    ]);
  });

  it("leaves selection unchanged when refresh fails", async () => {
    renameDownloadPath.mockResolvedValue({ cancelled: false, newPath: "C:\\new.stl" });
    const runDiskOp = vi.fn(async (opts: {
      run: () => Promise<{ cancelled: boolean }>;
      after?: () => Promise<void> | void;
    }) => {
      await opts.run();
      await opts.after?.();
    }) as never;
    const setDownloadsSelected = vi.fn();
    const setError = vi.fn();
    runDownloadsRename({
      path: "C:\\old.stl",
      typedName: "new",
      runDiskOp,
      refreshDownloads: vi.fn(async () => ({ status: "missing" as const })),
      setDownloadsSelected,
      setError,
    });
    await waitFor(() => expect(setError).toHaveBeenCalled());
    expect(setDownloadsSelected).not.toHaveBeenCalled();
  });
});