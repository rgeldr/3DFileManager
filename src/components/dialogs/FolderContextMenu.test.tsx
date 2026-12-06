import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FolderContextMenu, folderMenuWithDeleteStats, type FolderMenuState } from "./FolderContextMenu";

afterEach(cleanup);

function renderMenu(menu: FolderMenuState | null) {
  const calls = {
    onClose: vi.fn(),
    onNewInFolder: vi.fn(),
    onRenameFolder: vi.fn(),
    onDeleteFolder: vi.fn(),
    onDeleteFolderTree: vi.fn(),
    onTagFolder: vi.fn(),
    onSetCreator: vi.fn(),
    onReveal: vi.fn(),
    onRescan: vi.fn(),
  };
  render(<FolderContextMenu menu={menu} {...calls} />);
  return calls;
}

describe("Folder context menu", () => {
  it("offers the existing folder actions for a grid folder", () => {
    const calls = renderMenu({ x: 12, y: 24, folderId: 7, emptyDelete: true });
    const items = screen.getAllByRole("menuitem").map((item) => item.textContent);
    expect(items).toEqual([
      "New folder",
      "Rename",
      "Delete",
      "Delete Folder and all sub files/folders",
      "Tag contents…",
      "Set Creator…",
      "Show in Explorer",
      "Rescan",
    ]);
    expect(screen.queryByRole("menuitem", { name: "Duplicate" })).toBeNull();
    fireEvent.pointerDown(screen.getByRole("menuitem", { name: "Show in Explorer" }));
    expect(calls.onClose).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("menuitem", { name: "Show in Explorer" }));
    expect(calls.onReveal).toHaveBeenCalledWith(7);
    expect(calls.onClose).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("menuitem", { name: "Rename" }));
    expect(calls.onRenameFolder).toHaveBeenCalledWith(7);
    fireEvent.click(screen.getByRole("menuitem", { name: "Set Creator…" }));
    expect(calls.onSetCreator).toHaveBeenCalledWith(7);
    fireEvent.click(screen.getByRole("menuitem", { name: "Tag contents…" }));
    expect(calls.onTagFolder).toHaveBeenCalledWith(7);
    fireEvent.click(screen.getByRole("menuitem", { name: "New folder" }));
    expect(calls.onNewInFolder).toHaveBeenCalledWith(7);
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
    expect(calls.onDeleteFolder).toHaveBeenCalledWith(7);
    fireEvent.click(screen.getByRole("menuitem", { name: "Rescan" }));
    expect(calls.onRescan).toHaveBeenCalledWith(7);
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete Folder and all sub files/folders" }));
    expect(calls.onDeleteFolderTree).toHaveBeenCalledWith(7);
  });

  it("hides empty-only delete when the folder is not empty", () => {
    renderMenu({ x: 0, y: 0, folderId: 4, emptyDelete: false });
    expect(screen.queryByRole("menuitem", { name: "Delete" })).toBeNull();
    expect(screen.getByRole("menuitem", { name: "Delete Folder and all sub files/folders" })).toBeTruthy();
  });

  it("hides empty-only delete until stats say the folder is empty", () => {
    renderMenu({ x: 0, y: 0, folderId: 4, statsToken: 1 });
    expect(screen.queryByRole("menuitem", { name: "Delete" })).toBeNull();
    expect(screen.getByRole("menuitem", { name: "Delete Folder and all sub files/folders" })).toBeTruthy();
  });

  it("ignores folder stats that belong to an older menu", () => {
    const open = { x: 1, y: 2, folderId: 4, statsToken: 2 };
    const stats = { directChildFolders: 0, directFiles: 0 };
    expect(folderMenuWithDeleteStats(open, { folderId: 4, statsToken: 1 }, stats)).toEqual(open);
    expect(folderMenuWithDeleteStats(open, { folderId: 9, statsToken: 2 }, stats)).toEqual(open);
    expect(folderMenuWithDeleteStats(null, { folderId: 4, statsToken: 2 }, stats)).toBeNull();
    expect(folderMenuWithDeleteStats(open, { folderId: 4, statsToken: 2 }, stats)).toEqual({
      ...open,
      emptyDelete: true,
    });
    expect(
      folderMenuWithDeleteStats(open, { folderId: 4, statsToken: 2 }, { directChildFolders: 1, directFiles: 0 }),
    ).toEqual({ ...open, emptyDelete: false });
  });

  it("omits rename and delete on the library root", () => {
    const calls = renderMenu({ x: 0, y: 0, folderId: null });
    expect(screen.queryByRole("menuitem", { name: "Rename" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Delete" })).toBeNull();
    fireEvent.click(screen.getByRole("menuitem", { name: "Show in Explorer" }));
    expect(calls.onReveal).toHaveBeenCalledWith(null);
    fireEvent.click(screen.getByRole("menuitem", { name: "Tag contents…" }));
    expect(calls.onTagFolder).toHaveBeenCalledWith(null);
  });

  it("renders nothing when closed", () => {
    renderMenu(null);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("closes on Escape, an outside pointer, and scroll", () => {
    const calls = renderMenu({ x: 4, y: 8, folderId: 3 });
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.pointerDown(document.body);
    window.dispatchEvent(new Event("scroll"));
    expect(calls.onClose).toHaveBeenCalledTimes(3);
    fireEvent.keyDown(window, { key: "Enter" });
    expect(calls.onClose).toHaveBeenCalledTimes(3);
  });
});
