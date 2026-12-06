import { describe, expect, it } from "vitest";
import {
  browseAfterFolderDelete,
  browseAfterFolderTreeUpdate,
  FOLDER_REMOVED_NOTICE,
} from "./folderBrowseFallback";

describe("browseAfterFolderTreeUpdate", () => {
  const folders = [
    { id: 1, parentId: null, name: "Rootish", relpath: "Rootish", sortOrder: 0 },
    { id: 2, parentId: 1, name: "Child", relpath: "Rootish/Child", sortOrder: 0 },
  ];

  it("keeps browse when the folder still exists", () => {
    const result = browseAfterFolderTreeUpdate(
      { type: "folder", id: 2 },
      folders,
      folders,
    );
    expect(result.notice).toBeNull();
    expect(result.browse).toEqual({ type: "folder", id: 2 });
  });

  it("falls back to the parent folder when the current one disappears", () => {
    const next = [folders[0]];
    const result = browseAfterFolderTreeUpdate(
      { type: "folder", id: 2 },
      folders,
      next,
    );
    expect(result.browse).toEqual({ type: "folder", id: 1 });
    expect(result.notice).toBe(FOLDER_REMOVED_NOTICE);
  });

  it("falls back to root when parent is gone too", () => {
    const result = browseAfterFolderTreeUpdate(
      { type: "folder", id: 2 },
      folders,
      [],
    );
    expect(result.browse).toEqual({ type: "root" });
    expect(result.notice).toBe(FOLDER_REMOVED_NOTICE);
  });
});

describe("browseAfterFolderDelete", () => {
  const folders = [
    { id: 1, parentId: null, name: "Rootish", relpath: "Rootish", sortOrder: 0 },
    { id: 2, parentId: 1, name: "Child", relpath: "Rootish/Child", sortOrder: 0 },
    { id: 3, parentId: 1, name: "Sibling", relpath: "Rootish/Sibling", sortOrder: 1 },
  ];

  it("keeps the parent browse when deleting a child from the parent view", () => {
    const next = [folders[0], folders[2]];
    expect(
      browseAfterFolderDelete(2, { type: "folder", id: 1 }, folders, next),
    ).toEqual({ type: "folder", id: 1 });
  });

  it("moves to the parent when deleting the browsed folder", () => {
    const next = [folders[0], folders[2]];
    expect(
      browseAfterFolderDelete(2, { type: "folder", id: 2 }, folders, next),
    ).toEqual({ type: "folder", id: 1 });
  });

  it("moves to the surviving ancestor when deleting a folder above the current view", () => {
    const nested = [
      ...folders,
      { id: 4, parentId: 2, name: "Grandchild", relpath: "Rootish/Child/Grandchild", sortOrder: 0 },
    ];
    expect(
      browseAfterFolderDelete(2, { type: "folder", id: 4 }, nested, [folders[0], folders[2]]),
    ).toEqual({ type: "folder", id: 1 });
  });

  it("keeps the current folder when a late catalog still contains it", () => {
    const nested = [
      ...folders,
      { id: 4, parentId: 2, name: "Grandchild", relpath: "Rootish/Child/Grandchild", sortOrder: 0 },
    ];
    expect(
      browseAfterFolderDelete(2, { type: "folder", id: 4 }, nested, nested),
    ).toEqual({ type: "folder", id: 4 });
  });

  it("keeps browse when deleting an unrelated folder at root", () => {
    const rootFolders = [
      { id: 1, parentId: null, name: "A", relpath: "A", sortOrder: 0 },
      { id: 2, parentId: null, name: "B", relpath: "B", sortOrder: 1 },
    ];
    expect(
      browseAfterFolderDelete(2, { type: "folder", id: 1 }, rootFolders, [rootFolders[0]]),
    ).toEqual({ type: "folder", id: 1 });
  });
});
