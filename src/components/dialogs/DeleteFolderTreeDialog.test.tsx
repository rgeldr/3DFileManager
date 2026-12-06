import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(cleanup);
import type { LibraryModel } from "../../hooks/useLibrary";
import { DeleteFolderTreeDialog } from "./DeleteFolderTreeDialog";

describe("DeleteFolderTreeDialog", () => {
  it("renders nothing when closed", () => {
    render(
      <DeleteFolderTreeDialog
        app={
          {
            deleteTreeConfirm: null,
            setDeleteTreeConfirm: vi.fn(),
            performDeleteFolderTree: vi.fn(),
          } as unknown as LibraryModel
        }
      />,
    );
    expect(screen.queryByRole("heading")).toBeNull();
  });

  it("shows folder name and counts", () => {
    render(
      <DeleteFolderTreeDialog
        app={
          {
            deleteTreeConfirm: {
              id: 3,
              name: "Terrain",
              stats: {
                directChildFolders: 1,
                directFiles: 2,
                descendantFolders: 2,
                descendantFiles: 5,
              },
            },
            setDeleteTreeConfirm: vi.fn(),
            performDeleteFolderTree: vi.fn(),
          } as unknown as LibraryModel
        }
      />,
    );
    expect(screen.getByText("Terrain")).toBeTruthy();
    expect(screen.getByText(/2 subfolders/)).toBeTruthy();
    expect(screen.getByText(/5 files/)).toBeTruthy();
  });

  it("cancels the dialog", () => {
    const setDeleteTreeConfirm = vi.fn();
    render(
      <DeleteFolderTreeDialog
        app={
          {
            deleteTreeConfirm: {
              id: 3,
              name: "Minis",
              stats: {
                directChildFolders: 0,
                directFiles: 0,
                descendantFolders: 0,
                descendantFiles: 1,
              },
            },
            setDeleteTreeConfirm,
            performDeleteFolderTree: vi.fn(),
          } as unknown as LibraryModel
        }
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(setDeleteTreeConfirm).toHaveBeenCalledWith(null);
  });

  it("confirms tree delete", () => {
    const setDeleteTreeConfirm = vi.fn();
    const performDeleteFolderTree = vi.fn();
    render(
      <DeleteFolderTreeDialog
        app={
          {
            deleteTreeConfirm: {
              id: 3,
              name: "Minis",
              stats: {
                directChildFolders: 0,
                directFiles: 0,
                descendantFolders: 0,
                descendantFiles: 1,
              },
            },
            setDeleteTreeConfirm,
            performDeleteFolderTree,
          } as unknown as LibraryModel
        }
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Delete all" }));
    expect(performDeleteFolderTree).toHaveBeenCalledWith(3, "Minis");
    expect(setDeleteTreeConfirm).toHaveBeenCalledWith(null);
  });
});