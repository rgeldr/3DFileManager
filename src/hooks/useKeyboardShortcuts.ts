import { useEffect } from "react";
import { api } from "../api";
import {
  deleteKeyCommand,
  deleteKeyFocus,
  focusedFolderId,
  focusedGridFolderId,
  isTypingTarget,
} from "../lib/deleteKey";
import { runDownloadsRecycle } from "../lib/downloadsDelete";
import type { Browse, FileRow } from "../types";

type RunDisk = (opts: {
  title: string;
  cancellable: boolean;
  success: string;
  cancelled: string;
  run: () => Promise<{ cancelled: boolean }>;
  after?: () => Promise<void> | void;
}) => Promise<void>;

export function useKeyboardShortcuts(s: {
  browse: Browse;
  dialogOpen: boolean;
  folderTagTarget: { folderId: number | null; name: string } | null;
  fileMenu: { fileId: number } | null;
  downloadsMenu: unknown;
  downloadsSelected: string[];
  selected: number[];
  openDeleteFolderConfirm: (folderId: number) => void;
  files: FileRow[];
  runDiskOp: RunDisk;
  setSelected: (ids: number[]) => void;
  refreshLists: () => Promise<void>;
  refreshDownloads: () => Promise<import("../types").ListDownloadsResult>;
  setDownloadsSelected: (value: string[] | ((previous: string[]) => string[])) => void;
  setError: (message: string) => void;
  openRenameDownload: (path: string) => void;
  libraryBusy: { current: boolean };
}) {
  const {
    browse, dialogOpen, folderTagTarget, fileMenu, downloadsMenu, downloadsSelected, selected,
    openDeleteFolderConfirm, files, runDiskOp, setSelected, refreshLists, refreshDownloads,
    setDownloadsSelected, setError, openRenameDownload, libraryBusy,
  } = s;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const typing = isTypingTarget(event.target);
      const blocked = Boolean(dialogOpen || folderTagTarget || fileMenu || downloadsMenu);
      if (browse.type === "downloads") {
        if (typing || blocked) return;
        if (deleteKeyFocus(event.target) !== "grid") return;
        if (event.key === "F2") {
          if (libraryBusy.current || downloadsSelected.length !== 1) return;
          event.preventDefault();
          openRenameDownload(downloadsSelected[0]);
          return;
        }
        if (event.key !== "Delete") return;
        if (downloadsSelected.length === 0) return;
        event.preventDefault();
        runDownloadsRecycle({
          paths: downloadsSelected,
          runDiskOp,
          refreshDownloads,
          setDownloadsSelected,
          setError,
        });
        return;
      }
      const focus = deleteKeyFocus(event.target);
      const sidebarFolderId = focus === "sidebar"
        ? (focusedFolderId(event.target) ?? (browse.type === "folder" ? browse.id : null))
        : null;
      const gridFolderId = focus === "grid" ? focusedGridFolderId(event.target) : null;
      const command = deleteKeyCommand({
        key: event.key,
        typing,
        dialogOpen: blocked,
        focus,
        selectedCount: selected.length,
        folderId: sidebarFolderId,
        gridFolderId,
      });
      if (!command) return;
      event.preventDefault();
      if (command === "folder") {
        const targetFolderId = sidebarFolderId ?? gridFolderId;
        if (targetFolderId != null) {
          openDeleteFolderConfirm(targetFolderId);
        }
        return;
      }
      const ids = selected;
      if (ids.length === 0) return;
      const one = ids.length === 1 ? files.find((file) => file.id === ids[0]) : null;
      const title = one ? `Deleting "${one.sortName}"...` : `Deleting ${ids.length} files...`;
      const success = one ? `Deleted "${one.sortName}"` : `Deleted ${ids.length} files`;
      void runDiskOp({
        title,
        cancellable: true,
        success,
        cancelled: "Delete cancelled",
        run: () => api.deleteFiles(ids),
        after: async () => {
          setSelected([]);
          await refreshLists();
        },
      });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    browse,
    dialogOpen,
    downloadsMenu,
    downloadsSelected,
    fileMenu,
    files,
    folderTagTarget,
    openDeleteFolderConfirm,
    refreshDownloads,
    refreshLists,
    runDiskOp,
    selected,
    setDownloadsSelected,
    setError,
    openRenameDownload,
    libraryBusy,
  ]);
}
