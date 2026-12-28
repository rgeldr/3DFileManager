import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { FileRow } from "../types";
import { useKeyboardShortcuts } from "./useKeyboardShortcuts";

const deleteFiles = vi.fn();
const recycleDownloadPaths = vi.fn();

vi.mock("../api", () => ({
  api: {
    deleteFiles: (...args: unknown[]) => deleteFiles(...args),
    recycleDownloadPaths: (...args: unknown[]) => recycleDownloadPaths(...args),
  },
}));

function sidebarFolderTarget(folderId: number) {
  const sidebar = document.createElement("div");
  sidebar.className = "sidebar-scroll";
  const row = document.createElement("div");
  row.dataset.treeKey = `folder:${folderId}`;
  const label = document.createElement("span");
  row.appendChild(label);
  sidebar.appendChild(row);
  document.body.appendChild(sidebar);
  return label;
}

function gridTarget(folderId?: number) {
  const grid = document.createElement("div");
  grid.className = "grid-wrap";
  const tile = document.createElement("button");
  if (folderId != null) {
    tile.dataset.gridFolder = String(folderId);
  }
  grid.appendChild(tile);
  document.body.appendChild(grid);
  return tile;
}

function baseProps(overrides: Record<string, unknown> = {}) {
  const runDiskOp = vi.fn(async (opts: { title: string; run: () => Promise<{ cancelled: boolean }> }) => {
    await opts.run();
  });
  const files: FileRow[] = [{ id: 9, sortName: "benchy" } as FileRow];
  return {
    browse: { type: "root" as const },
    dialogOpen: false,
    folderTagTarget: null,
    fileMenu: null,
    selected: [9],
    openDeleteFolderConfirm: vi.fn(),
    files,
    runDiskOp,
    setSelected: vi.fn(),
    refreshLists: vi.fn(async () => undefined),
    downloadsMenu: null,
    downloadsSelected: [],
    refreshDownloads: vi.fn(async () => ({ status: "unset" as const })),
    setDownloadsSelected: vi.fn(),
    setError: vi.fn(),
    openRenameDownload: vi.fn(),
    libraryBusy: { current: false },
    ...overrides,
  };
}

afterEach(() => {
  cleanup();
  deleteFiles.mockReset();
  recycleDownloadPaths.mockReset();
  document.body.innerHTML = "";
});

describe("useKeyboardShortcuts", () => {
  it("deletes one selected file through runDiskOp", () => {
    const tile = gridTarget();
    const props = baseProps();
    renderHook(() => useKeyboardShortcuts(props));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(props.runDiskOp).toHaveBeenCalledWith(
      expect.objectContaining({ title: 'Deleting "benchy"...' }),
    );
    expect(deleteFiles).toHaveBeenCalledWith([9]);
  });

  it("uses a plural title for multiple files", () => {
    const tile = gridTarget();
    const props = baseProps({ selected: [1, 2, 3] });
    renderHook(() => useKeyboardShortcuts(props));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(props.runDiskOp).toHaveBeenCalledWith(expect.objectContaining({ title: "Deleting 3 files..." }));
  });

  it("ignores Delete while a dialog, tag target, or file menu is open", () => {
    const dialog = baseProps({ dialogOpen: true });
    renderHook(() => useKeyboardShortcuts(dialog));
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(dialog.runDiskOp).not.toHaveBeenCalled();

    const tag = baseProps({ folderTagTarget: { folderId: 1, name: "x" } });
    renderHook(() => useKeyboardShortcuts(tag));
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(tag.runDiskOp).not.toHaveBeenCalled();

    const menu = baseProps({ fileMenu: { fileId: 1 } });
    renderHook(() => useKeyboardShortcuts(menu));
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(menu.runDiskOp).not.toHaveBeenCalled();
  });

  it("deletes the focused sidebar folder instead of files", () => {
    const label = sidebarFolderTarget(12);
    const props = baseProps({ selected: [], browse: { type: "folder", id: 99 } });
    renderHook(() => useKeyboardShortcuts(props));
    act(() => {
      label.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(props.openDeleteFolderConfirm).toHaveBeenCalledWith(12);
    expect(props.runDiskOp).not.toHaveBeenCalled();
  });

  it("does not open folder delete for a focused grid file with no selection", () => {
    const tile = gridTarget();
    const props = baseProps({ selected: [] });
    renderHook(() => useKeyboardShortcuts(props));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(props.openDeleteFolderConfirm).not.toHaveBeenCalled();
    expect(props.runDiskOp).not.toHaveBeenCalled();
  });

  it("deletes selected files when the focused grid control is a folder", () => {
    const tile = gridTarget(15);
    const props = baseProps({ selected: [9] });
    renderHook(() => useKeyboardShortcuts(props));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(props.runDiskOp).toHaveBeenCalled();
    expect(props.openDeleteFolderConfirm).not.toHaveBeenCalled();
  });

  it("ignores Delete in an input inside the grid", () => {
    const grid = document.createElement("div");
    grid.className = "grid-wrap";
    const input = document.createElement("input");
    grid.appendChild(input);
    document.body.appendChild(grid);
    const props = baseProps({ selected: [9] });
    renderHook(() => useKeyboardShortcuts(props));
    act(() => {
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(props.openDeleteFolderConfirm).not.toHaveBeenCalled();
    expect(props.runDiskOp).not.toHaveBeenCalled();
  });

  it("opens folder delete when a grid folder tile is focused", () => {
    const tile = gridTarget(15);
    const props = baseProps({ selected: [] });
    renderHook(() => useKeyboardShortcuts(props));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(props.openDeleteFolderConfirm).toHaveBeenCalledWith(15);
    expect(props.runDiskOp).not.toHaveBeenCalled();
  });

  it("recycles downloads selection on Delete and ignores typing targets", () => {
    recycleDownloadPaths.mockResolvedValue({ failed: [], cancelled: false });
    const tile = gridTarget();
    const props = baseProps({
      browse: { type: "downloads" },
      selected: [],
      downloadsSelected: ["C:\\Users\\me\\Downloads\\a.stl", "C:\\Users\\me\\Downloads\\b.zip"],
    });
    renderHook(() => useKeyboardShortcuts(props));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(recycleDownloadPaths).toHaveBeenCalledWith([
      "C:\\Users\\me\\Downloads\\a.stl",
      "C:\\Users\\me\\Downloads\\b.zip",
    ]);

    recycleDownloadPaths.mockClear();
    const grid = document.createElement("div");
    grid.className = "grid-wrap";
    const input = document.createElement("input");
    grid.appendChild(input);
    document.body.appendChild(grid);
    act(() => {
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(recycleDownloadPaths).not.toHaveBeenCalled();
  });

  it("opens rename on F2 when exactly one download is selected", () => {
    const tile = gridTarget();
    const openRenameDownload = vi.fn();
    const props = baseProps({
      browse: { type: "downloads" },
      selected: [],
      downloadsSelected: ["C:\\Users\\me\\Downloads\\boat.stl"],
      openRenameDownload,
    });
    renderHook(() => useKeyboardShortcuts(props));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true }));
    });
    expect(openRenameDownload).toHaveBeenCalledWith("C:\\Users\\me\\Downloads\\boat.stl");
  });

  it("ignores F2 while typing in a grid input", () => {
    const openRenameDownload = vi.fn();
    const typingGrid = document.createElement("div");
    typingGrid.className = "grid-wrap";
    const input = document.createElement("input");
    typingGrid.appendChild(input);
    document.body.appendChild(typingGrid);
    renderHook(() =>
      useKeyboardShortcuts(
        baseProps({
          browse: { type: "downloads" },
          downloadsSelected: ["C:\\Users\\me\\Downloads\\boat.stl"],
          openRenameDownload,
        }),
      ),
    );
    act(() => {
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true }));
    });
    expect(openRenameDownload).not.toHaveBeenCalled();
  });

  it("ignores F2 while a dialog is open", () => {
    const tile = gridTarget();
    const dialogRename = vi.fn();
    renderHook(() =>
      useKeyboardShortcuts(
        baseProps({
          browse: { type: "downloads" },
          downloadsSelected: ["C:\\Users\\me\\Downloads\\boat.stl"],
          dialogOpen: true,
          openRenameDownload: dialogRename,
        }),
      ),
    );
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true }));
    });
    expect(dialogRename).not.toHaveBeenCalled();
  });

  it("ignores F2 while the downloads context menu is open", () => {
    const tile = gridTarget();
    const openRenameDownload = vi.fn();
    renderHook(() =>
      useKeyboardShortcuts(
        baseProps({
          browse: { type: "downloads" },
          downloadsSelected: ["C:\\Users\\me\\Downloads\\boat.stl"],
          downloadsMenu: { path: "C:\\Users\\me\\Downloads\\boat.stl" },
          openRenameDownload,
        }),
      ),
    );
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true }));
    });
    expect(openRenameDownload).not.toHaveBeenCalled();
  });

  it("ignores F2 while a disk job is running", () => {
    const tile = gridTarget();
    const openRenameDownload = vi.fn();
    renderHook(() =>
      useKeyboardShortcuts(
        baseProps({
          browse: { type: "downloads" },
          downloadsSelected: ["C:\\Users\\me\\Downloads\\boat.stl"],
          libraryBusy: { current: true },
          openRenameDownload,
        }),
      ),
    );
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true }));
    });
    expect(openRenameDownload).not.toHaveBeenCalled();
  });

  it("ignores F2 when focus is outside the Downloads grid", () => {
    const openRenameDownload = vi.fn();
    const outside = document.createElement("button");
    document.body.appendChild(outside);
    renderHook(() =>
      useKeyboardShortcuts(
        baseProps({
          browse: { type: "downloads" },
          downloadsSelected: ["C:\\Users\\me\\Downloads\\boat.stl"],
          openRenameDownload,
        }),
      ),
    );
    act(() => {
      outside.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true }));
    });
    expect(openRenameDownload).not.toHaveBeenCalled();
  });

  it("ignores F2 outside the Downloads view", () => {
    const tile = gridTarget();
    const openRenameDownload = vi.fn();
    renderHook(() =>
      useKeyboardShortcuts(
        baseProps({
          browse: { type: "root" },
          downloadsSelected: ["C:\\Users\\me\\Downloads\\boat.stl"],
          openRenameDownload,
        }),
      ),
    );
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true }));
    });
    expect(openRenameDownload).not.toHaveBeenCalled();
  });

  it("ignores F2 with zero or multiple downloads selected", () => {
    const tile = gridTarget();
    const openRenameDownload = vi.fn();
    const empty = baseProps({
      browse: { type: "downloads" },
      downloadsSelected: [],
      openRenameDownload,
    });
    renderHook(() => useKeyboardShortcuts(empty));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true }));
    });
    expect(openRenameDownload).not.toHaveBeenCalled();

    const multi = baseProps({
      browse: { type: "downloads" },
      downloadsSelected: ["C:\\a.stl", "C:\\b.stl"],
      openRenameDownload,
    });
    renderHook(() => useKeyboardShortcuts(multi));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true }));
    });
    expect(openRenameDownload).not.toHaveBeenCalled();
  });

  it("does not recycle downloads when the context menu or a dialog is open", () => {
    recycleDownloadPaths.mockResolvedValue({ failed: [], cancelled: false });
    const tile = gridTarget();
    const menu = baseProps({
      browse: { type: "downloads" },
      selected: [],
      downloadsSelected: ["C:\\Users\\me\\Downloads\\a.stl"],
      downloadsMenu: { path: "C:\\Users\\me\\Downloads\\a.stl" },
    });
    renderHook(() => useKeyboardShortcuts(menu));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(recycleDownloadPaths).not.toHaveBeenCalled();

    const dialog = baseProps({
      browse: { type: "downloads" },
      selected: [],
      downloadsSelected: ["C:\\Users\\me\\Downloads\\a.stl"],
      dialogOpen: true,
    });
    renderHook(() => useKeyboardShortcuts(dialog));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(recycleDownloadPaths).not.toHaveBeenCalled();
  });

  it("does not recycle downloads when nothing is selected or focus is outside the grid", () => {
    recycleDownloadPaths.mockResolvedValue({ failed: [], cancelled: false });
    const tile = gridTarget();
    const empty = baseProps({
      browse: { type: "downloads" },
      selected: [],
      downloadsSelected: [],
    });
    renderHook(() => useKeyboardShortcuts(empty));
    act(() => {
      tile.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(recycleDownloadPaths).not.toHaveBeenCalled();

    const outside = document.createElement("button");
    document.body.appendChild(outside);
    const selected = baseProps({
      browse: { type: "downloads" },
      selected: [],
      downloadsSelected: ["C:\\Users\\me\\Downloads\\a.stl"],
    });
    renderHook(() => useKeyboardShortcuts(selected));
    act(() => {
      outside.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(recycleDownloadPaths).not.toHaveBeenCalled();
  });

  it("removes the listener on unmount", () => {
    const props = baseProps();
    const { unmount } = renderHook(() => useKeyboardShortcuts(props));
    unmount();
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    });
    expect(props.runDiskOp).not.toHaveBeenCalled();
  });
});
