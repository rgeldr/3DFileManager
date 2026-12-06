import type { Browse, FolderRow } from "../types";

export const FOLDER_REMOVED_NOTICE =
  "This folder was removed or moved in another window.";

export function browseAfterFolderTreeUpdate(
  browse: Browse,
  previousFolders: FolderRow[],
  nextFolders: FolderRow[],
): { browse: Browse; notice: string | null } {
  if (browse.type !== "folder") {
    return { browse, notice: null };
  }
  if (nextFolders.some((folder) => folder.id === browse.id)) {
    return { browse, notice: null };
  }
  const previous = previousFolders.find((folder) => folder.id === browse.id);
  if (
    previous?.parentId != null &&
    nextFolders.some((folder) => folder.id === previous.parentId)
  ) {
    return {
      browse: { type: "folder", id: previous.parentId },
      notice: FOLDER_REMOVED_NOTICE,
    };
  }
  return { browse: { type: "root" }, notice: FOLDER_REMOVED_NOTICE };
}

function folderSubtreeIds(rootId: number, folders: FolderRow[]): Set<number> {
  const byParent = new Map<number | null, FolderRow[]>();
  for (const folder of folders) {
    const list = byParent.get(folder.parentId) ?? [];
    list.push(folder);
    byParent.set(folder.parentId, list);
  }
  const seen = new Set<number>();
  const stack = [rootId];
  while (stack.length > 0) {
    const id = stack.pop()!;
    if (seen.has(id)) continue;
    seen.add(id);
    for (const child of byParent.get(id) ?? []) {
      stack.push(child.id);
    }
  }
  return seen;
}

/** Keep browse when deleting a folder outside the current view; fall back when the view was removed. */
export function browseAfterFolderDelete(
  deletedFolderId: number,
  browse: Browse,
  previousFolders: FolderRow[],
  nextFolders: FolderRow[],
): Browse {
  if (browse.type !== "folder") {
    return browse;
  }
  const removed = folderSubtreeIds(deletedFolderId, previousFolders);
  if (!removed.has(browse.id)) {
    return browse;
  }
  if (nextFolders.some((folder) => folder.id === browse.id)) {
    return browse;
  }
  const previousById = new Map(previousFolders.map((folder) => [folder.id, folder]));
  const nextIds = new Set(nextFolders.map((folder) => folder.id));
  let current: number | null = browse.id;
  const seen = new Set<number>();
  while (current != null && !seen.has(current)) {
    seen.add(current);
    const row = previousById.get(current);
    if (!row) break;
    if (row.parentId != null && nextIds.has(row.parentId)) {
      return { type: "folder", id: row.parentId };
    }
    if (row.parentId == null) return { type: "root" };
    current = row.parentId;
  }
  return { type: "root" };
}
