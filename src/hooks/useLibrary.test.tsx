import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LIBRARY_SEARCH_LIMIT } from "../lib/tagFilter";
import { ThemeProvider } from "../theme/ThemeProvider";
import { useLibrary } from "./useLibrary";

const api = {
  bootstrap: vi.fn(),
  listFiles: vi.fn(),
  listCreators: vi.fn(),
  listTagCounts: vi.fn(),
  listTypeCounts: vi.fn(),
  importPaths: vi.fn(),
  setTheme: vi.fn(),
  setGridSize: vi.fn(),
  dragIconPath: vi.fn(async () => "/icon.png"),
  clearThumbnailCache: vi.fn(),
  createFolder: vi.fn(),
  renameFolder: vi.fn(),
  renameFile: vi.fn(),
  deleteFolder: vi.fn(),
  folderDeleteStats: vi.fn(),
  deleteFolderTree: vi.fn(),
  moveFiles: vi.fn(),
  moveFolder: vi.fn(),
  moveLibraryRoot: vi.fn(),
  exportLibraryBackup: vi.fn(),
  restoreLibraryBackup: vi.fn(),
  rescanLibrary: vi.fn(),
  rescanFolder: vi.fn(),
  prepareDragPaths: vi.fn(async () => ({ paths: [], skipped: [], reports: [] })),
  countFilesForScope: vi.fn(),
  addTagsUnderFolder: vi.fn(),
  listDownloads: vi.fn(),
  setDownloadsFolder: vi.fn(),
  applyBulkMeta: vi.fn(),
  renameDownloadPath: vi.fn(),
};

vi.mock("../api", () => ({
  api: new Proxy(
    {},
    {
      get(_target, prop: string) {
        return (...args: unknown[]) => {
          const fn = (api as Record<string, (...args: unknown[]) => unknown>)[prop];
          if (!fn) return Promise.resolve(undefined);
          return fn(...args);
        };
      },
    },
  ),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => undefined),
}));

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: vi.fn(async () => "1.0.0"),
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    setFocus: vi.fn(async () => undefined),
    onDragDropEvent: vi.fn(async () => () => undefined),
  }),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

vi.mock("@crabnebula/tauri-plugin-drag", () => ({
  startDrag: vi.fn(),
}));

vi.mock("../debugLog", () => ({
  debugLog: () => undefined,
}));

const settings = {
  libraryRoot: "/library",
  theme: "dark" as const,
  gridSize: "large" as const,
  sidebarWidth: 240,
  inspectorWidth: 320,
  previewHeight: 240,
  thumbRetry: 0,
  inspectorPinned: true,
  sidebarPinned: true,
  searchScope: "library" as const,
  detailsColumns: { name: 240, size: 96, modified: 176, added: 176, creator: 128 },
  externalPrograms: [],
  downloadsFolder: null,
  enableMcpServer: false,
  mcpPort: 17340,
  enableLanShare: false,
  lanPort: 17341,
  remoteLibrary: null,
};

function wrapper({ children }: { children: ReactNode }) {
  return <ThemeProvider initial="dark">{children}</ThemeProvider>;
}

function mockCatalog() {
  api.listFiles.mockResolvedValue([]);
  api.listCreators.mockResolvedValue([]);
  api.listTagCounts.mockResolvedValue([]);
  api.listTypeCounts.mockResolvedValue([]);
}

afterEach(async () => {
  cleanup();
  await new Promise((resolve) => setTimeout(resolve, 50));
  vi.useRealTimers();
  for (const value of Object.values(api)) value.mockReset();
  vi.restoreAllMocks();
});

describe("useLibrary", () => {
  it("counts the external programs dialog as an open dialog", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current.externalProgramsOpen).toBe(false);
    expect(result.current.dialogOpen).toBe(false);
    act(() => {
      result.current.setExternalProgramsOpen(true);
    });
    expect(result.current.dialogOpen).toBe(true);
  });

  it("skips a passive refresh when the list key is unchanged", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    await waitFor(() => expect(api.listFiles).toHaveBeenCalled());
    await act(async () => {
      await Promise.resolve();
    });
    const calls = api.listFiles.mock.calls.length;
    await act(async () => {
      await result.current.refreshLists(undefined, undefined, undefined, undefined, "passive");
    });
    expect(api.listFiles.mock.calls.length).toBe(calls);
  });

  it("writes printFilter into list and count calls", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    await waitFor(() => expect(api.listFiles).toHaveBeenCalled());
    api.listFiles.mockClear();
    api.listTagCounts.mockClear();
    api.listTypeCounts.mockClear();
    act(() => {
      result.current.setPrintFilter("want");
    });
    await waitFor(() => expect(api.listFiles).toHaveBeenCalled());
    expect(api.listFiles.mock.calls.at(-1)?.[0]).toMatchObject({ printFilter: "want" });
    expect(api.listTagCounts.mock.calls.at(-1)?.[0]).toMatchObject({ printFilter: "want" });
    expect(api.listTypeCounts.mock.calls.at(-1)?.[0]).toMatchObject({ printFilter: "want" });
  });

  it("rejects a second runDiskOp while one is busy", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    let release!: () => void;
    const gate = new Promise<{ cancelled: boolean }>((resolve) => {
      release = () => resolve({ cancelled: false });
    });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));

    let firstDone = false;
    act(() => {
      void result.current
        .runDiskOp({
          title: "Busy...",
          cancellable: false,
          success: "ok",
          cancelled: "no",
          run: () => gate,
        })
        .then(() => {
          firstDone = true;
        });
    });
    await act(async () => {
      await result.current.runDiskOp({
        title: "Second...",
        cancellable: false,
        success: "ok",
        cancelled: "no",
        run: async () => ({ cancelled: false }),
      });
    });
    expect(result.current.error).toMatch(/already running/);
    await act(async () => {
      release();
    });
    await waitFor(() => expect(firstDone).toBe(true));
  });

  it("reloads the tree after a successful import", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.importPaths.mockResolvedValue({
      importedCount: 1,
      importedIds: [7],
      duplicateCount: 0,
      unsupportedCount: 0,
      failed: [],
      recycleCount: 0,
      leftInPlace: 0,
      cancelled: false,
      pendingHashCount: 0,
    });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    api.bootstrap.mockResolvedValue({
      settings,
      folders: [{ id: 1, parentId: null, name: "FromZip", relpath: "FromZip", sortOrder: 0 }],
      missingCount: 0,
    });

    await act(async () => {
      await result.current.runImport(["/tmp/pack.zip"]);
    });

    expect(api.importPaths).toHaveBeenCalled();
    expect(result.current.folders.some((folder) => folder.name === "FromZip")).toBe(true);
    expect(result.current.summary?.importedIds).toEqual([7]);
  });

  it("clears filters when opening the containing folder", async () => {
    const folders = [{ id: 2, parentId: null, name: "Bases", relpath: "Bases", sortOrder: 0 }];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    mockCatalog();
    api.listFiles.mockResolvedValue([
      {
        id: 5,
        originalName: "base.stl",
        sortName: "base",
        storedRelpath: "Bases/base.stl",
        ext: "stl",
        sizeBytes: 1,
        sha256: "x",
        folderId: 2,
        creator: "",
        notes: "",
        sourceArchive: null,
        importedAt: 1,
        mtime: 1,
        thumbStatus: "ok",
        missing: false,
        tags: [],
        absolutePath: "/library/Bases/base.stl",
        thumbPath: null,
        printStatus: "unprinted",
        printCount: 0,
        lastPrintedAt: null,
      },
    ]);
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    await waitFor(() => expect(result.current.files.length).toBe(1));

    act(() => {
      result.current.setQuery("needle");
      result.current.setCreator("Ada");
      result.current.setSelectedTagIds([9]);
      result.current.setSelectedTypeIds(["stl"]);
    });
    act(() => {
      result.current.openContainingFolder(5);
    });

    expect(result.current.query).toBe("");
    expect(result.current.creator).toBe("");
    expect(result.current.selectedTagIds).toEqual([]);
    expect(result.current.selectedTypeIds).toEqual([]);
    expect(result.current.browse).toEqual({ type: "folder", id: 2 });
    expect(result.current.selected).toEqual([5]);
  });

  it("dedupes in-flight refreshLists calls with the same key", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    await waitFor(() => expect(api.listFiles).toHaveBeenCalled());
    let resolve!: (rows: unknown[]) => void;
    api.listFiles.mockImplementation(
      () =>
        new Promise((res) => {
          resolve = res;
        }),
    );
    const start = api.listFiles.mock.calls.length;
    let second!: Promise<void>;
    await act(async () => {
      void result.current.refreshLists();
      second = result.current.refreshLists();
    });
    resolve([]);
    await act(async () => {
      await second;
    });
    expect(api.listFiles.mock.calls.length).toBe(start + 1);
  });

  it("drops stale refreshLists results", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const row = (id: number, name: string) => ({
      id,
      originalName: name,
      sortName: name,
      storedRelpath: `${name}.stl`,
      ext: "stl",
      sizeBytes: 1,
      sha256: "x",
      folderId: null,
      creator: "",
      notes: "",
      sourceArchive: null,
      importedAt: 1,
      mtime: 1,
      thumbStatus: "ok",
      missing: false,
      tags: [],
      absolutePath: `/library/${name}.stl`,
      thumbPath: null,
      printStatus: "unprinted",
      printCount: 0,
      lastPrintedAt: null,
    });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    let resolveA!: (rows: unknown[]) => void;
    let resolveB!: (rows: unknown[]) => void;
    api.listFiles
      .mockImplementationOnce(
        () =>
          new Promise((res) => {
            resolveA = res;
          }),
      )
      .mockImplementationOnce(
        () =>
          new Promise((res) => {
            resolveB = res;
          }),
      );
    await act(async () => {
      void result.current.refreshLists();
      void result.current.refreshLists(undefined, "needle");
    });
    resolveB([row(2, "new")]);
    await waitFor(() => expect(result.current.files[0]?.id).toBe(2));
    resolveA([row(1, "old")]);
    await act(async () => {
      await Promise.resolve();
    });
    expect(result.current.files[0]?.id).toBe(2);
  });

  it("navigates folder history with Alt+ArrowLeft", async () => {
    const folders = [
      { id: 2, parentId: null, name: "A", relpath: "A", sortOrder: 0 },
      { id: 3, parentId: null, name: "B", relpath: "B", sortOrder: 1 },
    ];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setBrowse({ type: "folder", id: 2 });
      result.current.setBrowse({ type: "folder", id: 3 });
    });
    expect(result.current.browse).toEqual({ type: "folder", id: 3 });
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", altKey: true }));
    });
    expect(result.current.browse).toEqual({ type: "folder", id: 2 });
  });

  it("truncates library-wide search results", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    api.listCreators.mockResolvedValue([]);
    api.listTagCounts.mockResolvedValue([]);
    api.listTypeCounts.mockResolvedValue([]);
    const row = (id: number) => ({
      id,
      originalName: `f${id}`,
      sortName: `f${id}`,
      storedRelpath: `f${id}.stl`,
      ext: "stl",
      sizeBytes: 1,
      sha256: "x",
      folderId: null,
      creator: "",
      notes: "",
      sourceArchive: null,
      importedAt: 1,
      mtime: 1,
      thumbStatus: "ok",
      missing: false,
      tags: [],
      absolutePath: `/library/f${id}.stl`,
      thumbPath: null,
      printStatus: "unprinted",
      printCount: 0,
      lastPrintedAt: null,
    });
    api.listFiles.mockResolvedValue(Array.from({ length: LIBRARY_SEARCH_LIMIT + 1 }, (_, i) => row(i + 1)));
    api.listCreators.mockResolvedValue([]);
    api.listTagCounts.mockResolvedValue([]);
    api.listTypeCounts.mockResolvedValue([]);
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setQuery("needle");
    });
    await waitFor(() => expect(result.current.files.length).toBe(LIBRARY_SEARCH_LIMIT));
    expect(result.current.listTruncated).toBe(true);
  });

  it("skips missing folders when navigating history back", async () => {
    const folders = [
      { id: 2, parentId: null, name: "A", relpath: "A", sortOrder: 0 },
      { id: 3, parentId: null, name: "B", relpath: "B", sortOrder: 1 },
    ];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setBrowse({ type: "folder", id: 2 });
      result.current.setBrowse({ type: "folder", id: 3 });
      result.current.setBrowse({ type: "folder", id: 99 });
    });
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", altKey: true }));
    });
    expect(result.current.browse).toEqual({ type: "folder", id: 3 });
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", altKey: true }));
    });
    expect(result.current.browse).toEqual({ type: "folder", id: 2 });
  });

  it("finishes a fast disk op without showing a dialog or toast", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    await act(async () => {
      await result.current.runDiskOp({
        title: "Quick",
        cancellable: false,
        success: "Done",
        cancelled: "Nope",
        run: async () => ({ cancelled: false }),
      });
    });
    expect(result.current.diskDialog).toBeNull();
    expect(result.current.toast).toBeNull();
  });

  it("shows disk progress and toasts for slow operations", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    vi.useFakeTimers();
    let release!: () => void;
    const gate = new Promise<{ cancelled: boolean }>((resolve) => {
      release = () => resolve({ cancelled: true });
    });
    await act(async () => {
      void result.current.runDiskOp({
        title: "Slow job",
        cancellable: true,
        success: "Finished",
        cancelled: "Stopped",
        run: () => gate,
      });
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(result.current.diskDialog?.title).toBe("Slow job");
    await act(async () => {
      release();
      await Promise.resolve();
    });
    expect(result.current.diskDialog).toBeNull();
    expect(result.current.toast).toBe("Stopped");
    vi.useRealTimers();
  });

  it("records errors from runDiskOp and still refreshes", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    const callsBefore = api.listFiles.mock.calls.length;
    await act(async () => {
      await result.current.runDiskOp({
        title: "Fail",
        cancellable: false,
        success: "ok",
        cancelled: "no",
        run: async () => {
          throw new Error("disk blew up");
        },
      });
    });
    expect(result.current.error).toMatch(/disk blew up/);
    expect(result.current.diskDialog).toBeNull();
    expect(api.listFiles.mock.calls.length).toBeGreaterThan(callsBefore);
  });

  it("opens Downloads without a catalog query and clears both selections", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.listDownloads.mockResolvedValue({
      status: "ok",
      rows: [
        {
          name: "boat.stl",
          relativeDir: "prints",
          ext: "stl",
          sizeBytes: 4,
          mtime: 1,
          absolutePath: "/downloads/prints/boat.stl",
        },
      ],
      truncated: false,
    });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current.browse).toEqual({ type: "root" });
    act(() => {
      result.current.setSelected([7]);
    });
    api.listFiles.mockClear();
    api.setGridSize.mockClear();
    act(() => {
      result.current.setBrowse({ type: "downloads" });
    });
    await waitFor(() => expect(result.current.downloadsList.status).toBe("ok"));
    expect(result.current.selected).toEqual([]);
    expect(result.current.browse).toEqual({ type: "downloads" });
    expect(api.listFiles).not.toHaveBeenCalled();
    expect(api.setGridSize).not.toHaveBeenCalled();
    expect(result.current.settings?.gridSize).toBe("large");
    act(() => {
      result.current.setDownloadsSelected(["/downloads/prints/boat.stl"]);
    });
    act(() => {
      result.current.setBrowse({ type: "root" });
    });
    expect(result.current.downloadsSelected).toEqual([]);
  });

  it("imports into the dialog folder, keeps creator and tags, and opens the summary", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.listDownloads.mockResolvedValue({ status: "ok", rows: [], truncated: false });
    api.importPaths.mockResolvedValue({
      importedIds: [9, 10],
      importedCount: 2,
      duplicateCount: 0,
      unsupportedCount: 0,
      failed: [],
      recycleCount: 0,
      leftInPlace: 0,
      cancelled: false,
      pendingHashCount: 0,
    });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setImportCreator("Ada");
      result.current.setImportTags(["PLA"]);
      result.current.setImportTagText("benchy");
      result.current.setBrowse({ type: "downloads" });
    });
    await waitFor(() => expect(result.current.browse).toEqual({ type: "downloads" }));
    let started = false;
    await act(async () => {
      started = await result.current.runDownloadsImport(["/dl/a.stl", "/dl/pack.zip"], 2);
    });
    expect(started).toBe(true);
    expect(api.importPaths).toHaveBeenCalledWith(["/dl/a.stl", "/dl/pack.zip"], 2);
    expect(api.applyBulkMeta).not.toHaveBeenCalled();
    expect(result.current.importCreator).toBe("Ada");
    expect(result.current.importTags).toEqual(["PLA"]);
    expect(result.current.importTagText).toBe("benchy");
    expect(result.current.summary?.importedIds).toEqual([9, 10]);
    expect(result.current.browse).toEqual({ type: "folder", id: 2 });
    expect(result.current.selected).toEqual([9, 10]);
  });

  it("clears creator and tags when the next Add to library opens", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.listDownloads.mockResolvedValue({ status: "ok", rows: [], truncated: false });
    api.importPaths.mockResolvedValue({
      importedIds: [9],
      importedCount: 1,
      duplicateCount: 0,
      unsupportedCount: 0,
      failed: [],
      recycleCount: 0,
      leftInPlace: 0,
      cancelled: false,
      pendingHashCount: 0,
    });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setImportCreator("Maker World");
      result.current.setImportTags(["Angels", "FDM"]);
      result.current.setImportTagText("flexi");
      result.current.setBrowse({ type: "downloads" });
    });
    await waitFor(() => expect(result.current.browse).toEqual({ type: "downloads" }));
    await act(async () => {
      await result.current.runDownloadsImport(["D:\\Downloads\\a.stl"], null);
    });
    expect(result.current.importCreator).toBe("Maker World");
    expect(result.current.importTags).toEqual(["Angels", "FDM"]);
    expect(result.current.importTagText).toBe("flexi");
    act(() => {
      result.current.openAddToLibrary(["D:\\Downloads\\b.stl"]);
    });
    expect(result.current.importCreator).toBe("");
    expect(result.current.importTags).toEqual([]);
    expect(result.current.importTagText).toBe("");
    expect(result.current.addToLibraryPaths).toEqual(["D:\\Downloads\\b.stl"]);
  });

  it("stays on Downloads and still opens the summary when nothing was imported", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.listDownloads.mockResolvedValue({ status: "ok", rows: [], truncated: false });
    api.importPaths.mockResolvedValue({
      importedIds: [],
      importedCount: 0,
      duplicateCount: 1,
      unsupportedCount: 0,
      failed: [],
      recycleCount: 0,
      leftInPlace: 1,
      cancelled: false,
      pendingHashCount: 0,
    });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setBrowse({ type: "downloads" });
    });
    await waitFor(() => expect(result.current.downloadsList.status).toBe("ok"));
    await act(async () => {
      await result.current.runDownloadsImport(["/dl/a.stl"], null);
    });
    expect(api.importPaths).toHaveBeenCalledWith(["/dl/a.stl"], null);
    expect(result.current.browse).toEqual({ type: "downloads" });
    expect(result.current.summary?.importedCount).toBe(0);
    expect(result.current.selected).toEqual([]);
  });

  it("does not import when no Downloads paths are selected", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    let started = true;
    await act(async () => {
      started = await result.current.runDownloadsImport([], 2);
    });
    expect(started).toBe(false);
    expect(api.importPaths).not.toHaveBeenCalled();
    expect(result.current.summary).toBeNull();
  });

  it("does not start a second Downloads import while one is running", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    let release: (value: unknown) => void = () => undefined;
    api.importPaths.mockReturnValue(new Promise((resolve) => {
      release = resolve;
    }));
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    let first = Promise.resolve(false);
    act(() => {
      first = result.current.runDownloadsImport(["/dl/a.stl"], 2);
    });
    let second = true;
    await act(async () => {
      second = await result.current.runDownloadsImport(["/dl/b.stl"], 2);
    });
    expect(second).toBe(false);
    expect(api.importPaths).toHaveBeenCalledTimes(1);
    expect(result.current.error).toContain("already running");
    await act(async () => {
      release({
        importedIds: [1],
        importedCount: 1,
        duplicateCount: 0,
        unsupportedCount: 0,
        failed: [],
        recycleCount: 0,
        leftInPlace: 0,
        cancelled: false,
        pendingHashCount: 0,
      });
      expect(await first).toBe(true);
    });
  });

  it("ignores runImport with no paths", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    await act(async () => {
      await result.current.runImport([]);
    });
    expect(api.importPaths).not.toHaveBeenCalled();
  });

  it("selects a single imported file id", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.importPaths.mockResolvedValue({
      importedIds: [42],
      importedCount: 1,
      duplicateCount: 0,
      unsupportedCount: 0,
      failed: [],
      recycleCount: 0,
      leftInPlace: 0,
      cancelled: false,
      pendingHashCount: 0,
    });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    await act(async () => {
      await result.current.runImport(["C:\\imports\\one.stl"]);
    });
    expect(result.current.selected).toEqual([42]);
  });

  it("stores paths for the add-to-library dialog", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.openAddToLibrary(["C:\\Users\\me\\Downloads\\a.stl"]);
    });
    expect(result.current.addToLibraryPaths).toEqual(["C:\\Users\\me\\Downloads\\a.stl"]);
  });

  it("navigates folder history forward with Alt+ArrowRight", async () => {
    const folders = [
      { id: 2, parentId: null, name: "A", relpath: "A", sortOrder: 0 },
      { id: 3, parentId: null, name: "B", relpath: "B", sortOrder: 1 },
    ];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setBrowse({ type: "folder", id: 2 });
      result.current.setBrowse({ type: "folder", id: 3 });
    });
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", altKey: true }));
    });
    expect(result.current.browse).toEqual({ type: "folder", id: 2 });
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", altKey: true }));
    });
    expect(result.current.browse).toEqual({ type: "folder", id: 3 });
  });

  it("opens rename and delete folder prompts for known folders", async () => {
    const folders = [{ id: 2, parentId: null, name: "Prints", relpath: "Prints", sortOrder: 0 }];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    api.folderDeleteStats.mockResolvedValue({
      directChildFolders: 0,
      directFiles: 0,
      descendantFolders: 0,
      descendantFiles: 0,
    });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.openRenameFolderPrompt(2);
    });
    expect(result.current.namePrompt?.value).toBe("Prints");
    act(() => {
      result.current.openDeleteFolderConfirm(2);
    });
    await waitFor(() => {
      expect(result.current.deleteConfirm).toEqual({ id: 2, name: "Prints" });
    });
  });

  it("drops a stale folder-delete stats response", async () => {
    const folders = [
      { id: 2, parentId: null, name: "Prints", relpath: "Prints", sortOrder: 0 },
      { id: 3, parentId: null, name: "Minis", relpath: "Minis", sortOrder: 1 },
    ];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    mockCatalog();
    let resolvePrints: (value: unknown) => void = () => undefined;
    api.folderDeleteStats.mockImplementation((id: number) => {
      if (id === 2) {
        return new Promise((resolve) => {
          resolvePrints = resolve;
        });
      }
      return Promise.resolve({
        directChildFolders: 0,
        directFiles: 0,
        descendantFolders: 0,
        descendantFiles: 0,
      });
    });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.openDeleteFolderConfirm(2);
    });
    act(() => {
      result.current.openDeleteFolderConfirm(3);
    });
    await waitFor(() => {
      expect(result.current.deleteConfirm).toEqual({ id: 3, name: "Minis" });
    });
    await act(async () => {
      resolvePrints({
        directChildFolders: 2,
        directFiles: 4,
        descendantFolders: 2,
        descendantFiles: 4,
      });
    });
    expect(result.current.deleteConfirm).toEqual({ id: 3, name: "Minis" });
    expect(result.current.deleteTreeConfirm).toBeNull();
  });

  it("creates a folder from the name prompt", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.createFolder.mockResolvedValue(undefined);
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.openNewFolderPrompt(null);
    });
    await act(async () => {
      result.current.namePrompt?.onOk("Fresh");
    });
    expect(api.createFolder).toHaveBeenCalledWith(null, "Fresh");
  });

  it("records import API failures", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.importPaths.mockRejectedValue(new Error("import failed"));
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    await act(async () => {
      await result.current.runImport(["C:\\bad\\path.stl"]);
    });
    expect(result.current.error).toMatch(/import failed/);
    expect(result.current.busy).toBeNull();
  });

  it("rejects runImport while a library job is busy", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    vi.useFakeTimers();
    let release!: () => void;
    const gate = new Promise<{ cancelled: boolean }>((resolve) => {
      release = () => resolve({ cancelled: false });
    });
    act(() => {
      void result.current.runDiskOp({
        title: "Busy",
        cancellable: false,
        success: "ok",
        cancelled: "no",
        run: () => gate,
      });
    });
    await act(async () => {
      await result.current.runImport(["C:\\x.stl"]);
    });
    expect(result.current.error).toMatch(/already running/);
    expect(api.importPaths).not.toHaveBeenCalled();
    release();
    vi.useRealTimers();
  });

  it("renames a file through the name prompt and runDiskOp", async () => {
    const row = {
      id: 5,
      originalName: "part.stl",
      sortName: "part",
      storedRelpath: "part.stl",
      ext: "stl",
      sizeBytes: 1,
      sha256: "x",
      folderId: null,
      creator: "",
      notes: "",
      sourceArchive: null,
      importedAt: 1,
      mtime: 1,
      thumbStatus: "ok",
      missing: false,
      tags: [],
      absolutePath: "/library/part.stl",
      thumbPath: null,
      printStatus: "unprinted",
      printCount: 0,
      lastPrintedAt: null,
    };
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.listFiles.mockResolvedValue([row]);
    api.renameFile.mockResolvedValue({ cancelled: false });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.files.length).toBe(1));
    act(() => {
      result.current.openRenameFile(5);
    });
    await act(async () => {
      result.current.namePrompt?.onOk("renamed");
    });
    expect(api.renameFile).toHaveBeenCalledWith(5, "renamed");
  });

  it("navigates with the mouse back button", async () => {
    const folders = [
      { id: 2, parentId: null, name: "A", relpath: "A", sortOrder: 0 },
      { id: 3, parentId: null, name: "B", relpath: "B", sortOrder: 1 },
    ];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setBrowse({ type: "folder", id: 2 });
      result.current.setBrowse({ type: "folder", id: 3 });
    });
    act(() => {
      window.dispatchEvent(new MouseEvent("mouseup", { button: 3, bubbles: true }));
    });
    expect(result.current.browse).toEqual({ type: "folder", id: 2 });
  });

  it("ignores history navigation while a dialog is open", async () => {
    const folders = [
      { id: 2, parentId: null, name: "A", relpath: "A", sortOrder: 0 },
      { id: 3, parentId: null, name: "B", relpath: "B", sortOrder: 1 },
    ];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setBrowse({ type: "folder", id: 2 });
      result.current.setBrowse({ type: "folder", id: 3 });
      result.current.setError("blocked");
    });
    act(() => {
      window.dispatchEvent(new MouseEvent("mouseup", { button: 3, bubbles: true }));
    });
    expect(result.current.browse).toEqual({ type: "folder", id: 3 });
  });

  it("ignores empty add-to-library paths", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setImportCreator("Maker World");
      result.current.setImportTags(["Angels", "FDM"]);
      result.current.setImportTagText("flexi");
      result.current.openAddToLibrary([]);
    });
    expect(result.current.addToLibraryPaths).toBeNull();
    expect(result.current.importCreator).toBe("Maker World");
    expect(result.current.importTags).toEqual(["Angels", "FDM"]);
    expect(result.current.importTagText).toBe("flexi");
  });

  it("moves a folder through runDiskOp", async () => {
    const folders = [{ id: 2, parentId: null, name: "Prints", relpath: "Prints", sortOrder: 0 }];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    mockCatalog();
    api.moveFolder.mockResolvedValue({ cancelled: false });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.onMoveFolder(2, null);
    });
    expect(api.moveFolder).toHaveBeenCalledWith(2, null);
  });

  it("deletes a folder through runDiskOp", async () => {
    const folders = [
      { id: 1, parentId: null, name: "Rootish", relpath: "Rootish", sortOrder: 0 },
      { id: 2, parentId: 1, name: "Prints", relpath: "Rootish/Prints", sortOrder: 0 },
    ];
    api.bootstrap.mockResolvedValue({ settings, folders, missingCount: 0 });
    mockCatalog();
    api.deleteFolder.mockResolvedValue({ cancelled: false });
    const nextFolders = [folders[0]];
    api.bootstrap
      .mockResolvedValueOnce({ settings, folders, missingCount: 0 })
      .mockResolvedValue({ settings, folders: nextFolders, missingCount: 0 });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setBrowse({ type: "folder", id: 1 });
    });
    await act(async () => {
      result.current.performDeleteFolder(2, "Prints");
    });
    expect(api.deleteFolder).toHaveBeenCalledWith(2);
    await waitFor(() => {
      expect(result.current.browse).toEqual({ type: "folder", id: 1 });
    });
  });

  it("ignores rename prompts for missing folders", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.openRenameFolderPrompt(99);
    });
    expect(result.current.namePrompt).toBeNull();
  });

  it("opens a Downloads rename prompt with the row full name", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.listDownloads.mockResolvedValue({
      status: "ok",
      truncated: false,
      rows: [
        {
          name: "hull.stl",
          relativeDir: "prints",
          ext: "stl",
          sizeBytes: 1,
          mtime: 1,
          absolutePath: "/downloads/prints/hull.stl",
        },
      ],
    });
    api.renameDownloadPath.mockResolvedValue({ cancelled: false, newPath: "/downloads/prints/bow.stl" });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setBrowse({ type: "downloads" });
    });
    await waitFor(() => expect(result.current.downloadsList.status).toBe("ok"));
    act(() => {
      result.current.openRenameDownload("/downloads/prints/hull.stl");
    });
    expect(result.current.namePrompt?.value).toBe("hull.stl");
    act(() => {
      result.current.setDownloadsSelected(["/downloads/prints/hull.stl"]);
    });
    api.listDownloads.mockResolvedValue({
      status: "ok",
      truncated: false,
      rows: [
        {
          name: "bow.stl",
          relativeDir: "prints",
          ext: "stl",
          sizeBytes: 1,
          mtime: 1,
          absolutePath: "/downloads/prints/bow.stl",
        },
      ],
    });
    await act(async () => {
      result.current.namePrompt?.onOk("bow");
    });
    expect(api.renameDownloadPath).toHaveBeenCalledWith("/downloads/prints/hull.stl", "bow");
    await waitFor(() => expect(result.current.downloadsSelected).toEqual(["/downloads/prints/bow.stl"]));
    expect(api.listDownloads.mock.calls.length).toBeGreaterThan(1);
    expect(result.current.downloadsList.status).toBe("ok");
    expect(result.current.selectedDownloadRow?.name).toBe("bow.stl");
    expect(result.current.selectedDownloadRow?.relativeDir).toBe("prints");
  });

  it("uses the path basename when the Downloads rename row is missing", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    api.listDownloads.mockResolvedValue({ status: "ok", truncated: false, rows: [] });
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.setBrowse({ type: "downloads" });
    });
    await waitFor(() => expect(result.current.downloadsList.status).toBe("ok"));
    act(() => {
      result.current.openRenameDownload("/downloads/prints/orphan.stl");
    });
    expect(result.current.namePrompt?.value).toBe("orphan.stl");
  });

  it("does not open Downloads rename while a disk job is running", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.libraryBusy.current = true;
      result.current.openRenameDownload("/downloads/hull.stl");
    });
    expect(result.current.namePrompt).toBeNull();
    expect(result.current.error).toMatch(/already running/);
  });

  it("ignores rename file prompts for missing files", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      result.current.openRenameFile(404);
    });
    expect(result.current.namePrompt).toBeNull();
  });

  it("does not refresh catalog lists after the hook unmounts and mocks are cleared", async () => {
    api.bootstrap.mockResolvedValue({ settings, folders: [], missingCount: 0 });
    mockCatalog();
    const { result, unmount } = renderHook(() => useLibrary(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    unmount();
    for (const value of Object.values(api)) value.mockReset();
    await new Promise((resolve) => setTimeout(resolve, 80));
    expect(api.listTypeCounts).not.toHaveBeenCalled();
    expect(api.listFiles).not.toHaveBeenCalled();
  });
});
