import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { CheckMenuItem } from "@tauri-apps/api/menu";
import { api } from "../api";
import { useTheme } from "../theme/ThemeProvider";
import { DEFAULT_DETAILS_COLUMNS } from "../lib/detailsColumns";
import type { Browse, DetailsColumns, DragReport, DownloadRow, FileRow, FolderDeleteStats, FolderRow, ImportSummary, LibrarySort, ListDownloadsResult, Settings, TagCount, TagMatchMode, TypeCount, ViewMode } from "../types";
import { DEFAULT_DOWNLOAD_SORT, type DownloadSort } from "../lib/downloadsSort";
import {
  acceptHistoryClick,
  emptyHistory,
  historyButton,
  historyKey,
  moveHistory,
  pushFolder,
  samePlace,
  targetFolderId as browseTargetFolderId,
} from "../lib/folderHistory";
import { downloadsImportNavigation } from "../lib/downloadsImport";
import { runDownloadsRename } from "../lib/downloadsRename";
import { browseContainingFolder, containingFolderPlace } from "../lib/containingFolder";
import { browseAfterFolderDelete } from "../lib/folderBrowseFallback";
import { libraryListScope, libraryRefreshKey, librarySearchLimit, tagCountScope, truncateLibraryList } from "../lib/tagFilter";
import { extsForSelectedTypes, mergeTypeCounts } from "../lib/typeFilter";
import { useLibraryEffects } from "./useLibraryEffects";
import { useLibraryChanged } from "./useLibraryChanged";
import { useSelection } from "./useSelection";
import { LIBRARY_JOB_BUSY_MESSAGE } from "../lib/libraryJobBusy";
import {
  emptyProgress,
  type Actions,
  type DiskDialog,
  type DiskProgress,
  type FileDrag,
} from "./libraryTypes";

export function useLibrary() {
  const { theme, setTheme } = useTheme();
  const [ready, setReady] = useState(false);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [folders, setFolders] = useState<FolderRow[]>([]);
  const [files, setFiles] = useState<FileRow[]>([]);
  const [listTruncated, setListTruncated] = useState(false);
  const [history, setHistory] = useState(emptyHistory);
  const browse = history.current;
  const setBrowse = useCallback((next: Browse) => {
    setHistory((current) => pushFolder(current, next));
  }, []);
  const [query, setQuery] = useState("");
  const [creator, setCreator] = useState("");
  const [selectedTagIds, setSelectedTagIds] = useState<number[]>([]);
  const [selectedTypeIds, setSelectedTypeIds] = useState<string[]>([]);
  const [printFilter, setPrintFilter] = useState("all");
  const [printLogTarget, setPrintLogTarget] = useState<{ fileIds: number[]; name: string } | null>(null);
  const [printStatusTarget, setPrintStatusTarget] = useState<{ fileIds: number[]; name: string } | null>(null);
  const [printQueueOpen, setPrintQueueOpen] = useState(false);
  const [typeCounts, setTypeCounts] = useState<TypeCount[]>(() => mergeTypeCounts([]));
  const [tagMatch, setTagMatch] = useState<TagMatchMode>("any");
  const [sort, setSort] = useState<LibrarySort>({ field: "name", direction: "asc" });
  const [creators, setCreators] = useState<string[]>([]);
  const [creatorOptions, setCreatorOptions] = useState<string[]>([]);
  const [tags, setTags] = useState<string[]>([]);
  const [tagCounts, setTagCounts] = useState<TagCount[]>([]);
  const [missingCount, setMissingCount] = useState(0);
  const [missingOpen, setMissingOpen] = useState(false);
  const [missingFiles, setMissingFiles] = useState<FileRow[]>([]);
  const [chosenRoot, setChosenRoot] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [progress, setProgress] = useState<{ current: number; total: number; message: string } | null>(null);
  const [summary, setSummary] = useState<ImportSummary | null>(null);
  const [importCreator, setImportCreator] = useState("");
  const [importTags, setImportTags] = useState<string[]>([]);
  const [importTagText, setImportTagText] = useState("");
  const [folderTagTarget, setFolderTagTarget] = useState<{ folderId: number | null; name: string; fileIds?: number[] } | null>(null);
  const [creatorTarget, setCreatorTarget] = useState<{ folderId: number | null; name: string; fileIds?: number[] } | null>(null);
  const [creatorValue, setCreatorValue] = useState("");
  const [includeSubfolders, setIncludeSubfolders] = useState(true);
  const [creatorFileCount, setCreatorFileCount] = useState<number | null>(null);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [tagColorOpen, setTagColorOpen] = useState(false);
  const [externalProgramsOpen, setExternalProgramsOpen] = useState(false);
  const [mcpOpen, setMcpOpen] = useState(false);
  const [lanShareOpen, setLanShareOpen] = useState(false);
  const [lanConnectOpen, setLanConnectOpen] = useState(false);
  const [printersOpen, setPrintersOpen] = useState(false);
  const [aboutVersion, setAboutVersion] = useState<string | null>(null);
  const [aboutVersionFailed, setAboutVersionFailed] = useState(false);
  const [dragFailure, setDragFailure] = useState<{ message: string; fileId: number } | null>(null);
  const [fileMenu, setFileMenu] = useState<{ x: number; y: number; fileId: number } | null>(null);
  const [sidebarWidth, setSidebarWidth] = useState(240);
  const [inspectorWidth, setInspectorWidth] = useState(320);
  const [inspectorPinned, setInspectorPinned] = useState(true);
  const [sidebarPinned, setSidebarPinned] = useState(true);
  const [previewHeight, setPreviewHeight] = useState(240);
  const [detailsColumns, setDetailsColumns] = useState<DetailsColumns>(DEFAULT_DETAILS_COLUMNS);
  const [folderTagInput, setFolderTagInput] = useState("");
  const [folderTagFileCount, setFolderTagFileCount] = useState<number | null>(null);
  const [namePrompt, setNamePrompt] = useState<null | { title: string; value: string; onOk: (value: string) => void }>(null);
  const [deleteConfirm, setDeleteConfirm] = useState<null | { id: number; name: string }>(null);
  const [deleteTreeConfirm, setDeleteTreeConfirm] = useState<
    null | { id: number; name: string; stats: FolderDeleteStats }
  >(null);
  const [error, setError] = useState<string | null>(null);
  const [diskDialog, setDiskDialog] = useState<DiskDialog | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const dragRef = useRef<FileDrag | null>(null);
  const filesRef = useRef(files);
  filesRef.current = files;
  const foldersRef = useRef(folders);
  foldersRef.current = folders;
  const browseRef = useRef(browse);
  browseRef.current = browse;
  const deleteStatsSeq = useRef(0);
  const historyRef = useRef(history);
  historyRef.current = history;
  const tryStartRef = useRef<() => void>(() => undefined);
  const prefetchRef = useRef<(ids: number[]) => void>(() => undefined);
  const { selected, setSelected, onSelect, selectedFile } = useSelection(files, prefetchRef);
  const dragPrepCache = useRef<{ key: string; paths: string[]; skipped: string[]; reports: DragReport[] } | null>(null);
  const actions = useRef<Actions>({
    importFolder: () => undefined,
    importArchive: () => undefined,
    moveLibrary: () => undefined,
    backupLibrary: () => undefined,
    restoreLibrary: () => undefined,
    rescan: () => undefined,
    clearThumbs: () => undefined,
    setTheme: () => undefined,
    setGrid: () => undefined,
    showAbout: () => undefined,
    openTagColors: () => undefined,
    openExternalPrograms: () => undefined,
    openMcpServer: () => undefined,
    openLanShare: () => undefined,
    openLanConnect: () => undefined,
    disconnectLanLibrary: () => undefined,
    openPrinters: () => undefined,
    openPrintQueue: () => undefined,
    setDownloadsFolder: () => undefined,
    openNewWindow: () => undefined,
  });
  const themeItems = useRef<{ dark?: CheckMenuItem; light?: CheckMenuItem }>({});
  const gridItems = useRef<Partial<Record<ViewMode, CheckMenuItem>>>({});
  const [thumbNonce, setThumbNonce] = useState(0);
  const thumbGeneration = useRef(0);
  const gridScrollRef = useRef<HTMLDivElement>(null);
  const dragIconRef = useRef<string | null>(null);
  const sidebarWidthRef = useRef(sidebarWidth);
  const inspectorWidthRef = useRef(inspectorWidth);
  sidebarWidthRef.current = sidebarWidth;
  inspectorWidthRef.current = inspectorWidth;
  const [previewIconsEnabled, setPreviewIconsEnabled] = useState(false);
  const [folderExpandHint, setFolderExpandHint] = useState<{ key: string; nonce: number } | null>(null);
  const [downloadsList, setDownloadsList] = useState<ListDownloadsResult>({ status: "unset" });
  const downloadsListRef = useRef(downloadsList);
  downloadsListRef.current = downloadsList;
  const [downloadsTruncated, setDownloadsTruncated] = useState(false);
  const [downloadSort, setDownloadSort] = useState<DownloadSort>(DEFAULT_DOWNLOAD_SORT);
  const [downloadsSelected, setDownloadsSelected] = useState<string[]>([]);
  const [downloadsMenu, setDownloadsMenu] = useState<{ x: number; y: number; path: string; selection: string[] } | null>(null);
  const [addToLibraryPaths, setAddToLibraryPaths] = useState<string[] | null>(null);
  const libraryBusy = useRef(false);
  const diskProgress = useRef<DiskProgress>(emptyProgress());
  const toastTimer = useRef<number | null>(null);

  const libraryName = useMemo(() => {
    const root = settings?.libraryRoot;
    if (!root) return "Library";
    const parts = root.split(/[\\/]/).filter(Boolean);
    return parts[parts.length - 1] || "Library";
  }, [settings]);

  const targetFolderId = browseTargetFolderId(browse);
  const listKeyRef = useRef<string | null>(null);
  const inflightRef = useRef<{ key: string; promise: Promise<void> } | null>(null);
  const refreshGen = useRef(0);

  const refreshLists = useCallback(async (
    nextBrowse = browse,
    nextQuery = query,
    nextCreator = creator,
    nextSort = sort,
    mode?: "passive",
  ) => {
    if (nextBrowse.type === "downloads") {
      return;
    }
    const searchScope = settings?.searchScope ?? "library";
    const key = libraryRefreshKey({
      browse: nextBrowse,
      query: nextQuery,
      creator: nextCreator,
      selectedTagIds,
      selectedTypeIds,
      tagMatch,
      sort: nextSort,
      scope: searchScope,
      printFilter,
    });
    if (mode === "passive" && (listKeyRef.current === key || inflightRef.current?.key === key)) return;
    const pending = inflightRef.current;
    if (pending?.key === key) return pending.promise;
    const gen = ++refreshGen.current;
    const listed = libraryListScope({
      browse: nextBrowse,
      query: nextQuery,
      creator: nextCreator,
      selectedTagCount: selectedTagIds.length,
      selectedTypeCount: selectedTypeIds.length,
      printFilter,
      scope: searchScope,
    });
    const scope = { folder: listed.folder, folderId: listed.folderId, query: nextQuery, creator: listed.creator };
    const searchLimit = librarySearchLimit(listed.folder);
    const exts = extsForSelectedTypes(selectedTypeIds);
    const scopedCreators =
      searchScope === "folder" && nextBrowse.type === "folder"
        ? api.listCreators({ folder: "subtree", folderId: nextBrowse.id })
        : null;
    const promise = (async () => {
      const [rows, creatorRows, tagRows, typeRows, subtreeCreators] = await Promise.all([
        api.listFiles({
          ...scope,
          tag: "",
          tagIds: selectedTagIds,
          tagMatch,
          exts,
          sort: nextSort.field,
          sortDirection: nextSort.direction,
          limit: searchLimit == null ? undefined : searchLimit + 1,
          printFilter,
        }),
        api.listCreators(),
        api.listTagCounts({ ...tagCountScope({ listed: scope, query: nextQuery, scope: searchScope }), exts, printFilter }),
        api.listTypeCounts({ ...scope, tagIds: selectedTagIds, tagMatch, printFilter }),
        scopedCreators ?? Promise.resolve(null),
      ]);
      if (gen !== refreshGen.current) return;
      const page = truncateLibraryList(rows, searchLimit);
      setFiles(page.rows);
      setListTruncated(page.truncated);
      setCreators(creatorRows);
      setCreatorOptions(subtreeCreators ?? creatorRows);
      setTagCounts(tagRows);
      setTypeCounts(mergeTypeCounts(typeRows));
      setTags(tagRows.map((tag) => tag.name));
      listKeyRef.current = key;
    })();
    inflightRef.current = { key, promise };
    try {
      await promise;
    } finally {
      if (inflightRef.current?.promise === promise) inflightRef.current = null;
    }
  }, [browse, creator, query, selectedTagIds, selectedTypeIds, sort, tagMatch, printFilter, settings?.searchScope]);

  const refreshDownloads = useCallback(async (): Promise<ListDownloadsResult> => {
    const result = await api.listDownloads();
    setDownloadsList(result);
    setDownloadsTruncated(result.status === "ok" && result.truncated);
    return result;
  }, []);

  const applyDownloadsFolder = useCallback(async (path: string | null) => {
    const nextSettings = await api.setDownloadsFolder(path);
    setSettings((current) => (current ? { ...current, downloadsFolder: nextSettings.downloadsFolder } : nextSettings));
    if (browse.type === "downloads") {
      await refreshDownloads();
    }
  }, [browse.type, refreshDownloads]);

  useEffect(() => {
    if (browse.type !== "downloads") {
      setDownloadsSelected([]);
      return;
    }
    setSelected([]);
    void refreshDownloads().catch((err) => setError(String(err)));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- refresh when entering Downloads only
  }, [browse.type]);

  const reloadTree = useCallback(async (): Promise<FolderRow[]> => {
    const boot = await api.bootstrap();
    setFolders(boot.folders);
    setMissingCount(boot.missingCount);
    setSettings(boot.settings);
    return boot.folders;
  }, []);

  const finishFolderDelete = useCallback(async (deletedFolderId: number) => {
    const previousFolders = foldersRef.current;
    const nextFolders = await reloadTree();
    const adjusted = browseAfterFolderDelete(
      deletedFolderId,
      browseRef.current,
      previousFolders,
      nextFolders,
    );
    setBrowse(adjusted);
    setSelected([]);
    await refreshLists(adjusted);
  }, [refreshLists, reloadTree, setBrowse, setSelected]);

  const showToast = useCallback((message: string) => {
    if (toastTimer.current != null) window.clearTimeout(toastTimer.current);
    setToast(message);
    toastTimer.current = window.setTimeout(() => setToast(null), 2500);
  }, []);

  const runDiskOp = useCallback(async (opts: {
    title: string;
    cancellable: boolean;
    success: string;
    cancelled: string;
    run: () => Promise<{ cancelled: boolean }>;
    after?: () => Promise<void> | void;
    tree?: boolean;
  }) => {
    if (libraryBusy.current) {
      setError(LIBRARY_JOB_BUSY_MESSAGE);
      return;
    }
    libraryBusy.current = true;
    diskProgress.current = { ...emptyProgress(), cancellable: opts.cancellable };
    let revealed = false;
    const timer = window.setTimeout(() => {
      revealed = true;
      const progress = diskProgress.current;
      setDiskDialog({
        ...progress,
        title: opts.title,
        cancellable: opts.cancellable && progress.cancellable,
      });
    }, 300);
    try {
      const outcome = await opts.run();
      window.clearTimeout(timer);
      setDiskDialog(null);
      if (opts.after) await opts.after();
      else await refreshLists();
      if (opts.tree) await reloadTree();
      if (revealed) showToast(outcome.cancelled ? opts.cancelled : opts.success);
    } catch (err) {
      window.clearTimeout(timer);
      setDiskDialog(null);
      setError(String(err));
      await refreshLists().catch(() => undefined);
    } finally {
      libraryBusy.current = false;
    }
  }, [refreshLists, reloadTree, showToast]);

  const onMoveFolder = useCallback((id: number, parentId: number | null) => {
    const name = folders.find((item) => item.id === id)?.name ?? "folder";
    const expandKey = parentId == null ? "root" : `folder:${parentId}`;
    void runDiskOp({
      title: `Moving "${name}"...`,
      cancellable: true,
      success: `Moved "${name}"`,
      cancelled: "Move cancelled",
      run: () => api.moveFolder(id, parentId),
      tree: true,
      after: async () => {
        setFolderExpandHint((hint) => ({ key: expandKey, nonce: (hint?.nonce ?? 0) + 1 }));
        await refreshLists();
      },
    });
  }, [folders, refreshLists, reloadTree, runDiskOp, setFolderExpandHint]);

  const openNewFolderPrompt = useCallback((parentId: number | null) => {
    setNamePrompt({
      title: "New folder",
      value: "",
      onOk: (value) => {
        const expandKey = parentId == null ? "root" : `folder:${parentId}`;
        void api.createFolder(parentId, value)
          .then(async () => {
            setFolderExpandHint((hint) => ({ key: expandKey, nonce: (hint?.nonce ?? 0) + 1 }));
            await reloadTree();
            return refreshLists();
          })
          .catch((err) => setError(String(err)));
      },
    });
  }, [refreshLists, reloadTree]);

  const openRenameFolderPrompt = useCallback((folderId: number) => {
    const folder = folders.find((item) => item.id === folderId);
    if (!folder) return;
    setNamePrompt({
      title: "Rename folder",
      value: folder.name,
      onOk: (value) => {
        void runDiskOp({
          title: `Renaming "${folder.name}"...`,
          cancellable: false,
          success: `Renamed "${value}"`,
          cancelled: "Rename cancelled",
          run: () => api.renameFolder(folder.id, value),
          tree: true,
        });
      },
    });
  }, [folders, runDiskOp]);

  const openContainingFolder = useCallback((fileId: number) => {
    const file = filesRef.current.find((item) => item.id === fileId);
    const result = containingFolderPlace(file, foldersRef.current);
    if (!result.ok) {
      setError(result.message);
      return;
    }
    setQuery("");
    setCreator("");
    setSelectedTagIds([]);
    setSelectedTypeIds([]);
    setHistory((current) => browseContainingFolder(current, result.place));
    setSelected([fileId]);
  }, [setSelected]);

  const openRenameFile = useCallback((fileId: number) => {
    const file = filesRef.current.find((item) => item.id === fileId);
    if (!file) return;
    const shown = file.ext ? `${file.sortName}.${file.ext}` : file.sortName;
    setNamePrompt({
      title: "Rename",
      value: shown,
      onOk: (value) => {
        void runDiskOp({
          title: `Renaming "${shown}"...`,
          cancellable: false,
          success: `Renamed "${value.trim()}"`,
          cancelled: "Rename cancelled",
          run: () => api.renameFile(file.id, value),
        });
      },
    });
  }, [runDiskOp]);

  const openRenameDownload = useCallback((path: string) => {
    if (libraryBusy.current) {
      setError(LIBRARY_JOB_BUSY_MESSAGE);
      return;
    }
    const list = downloadsListRef.current;
    let shown = path.replace(/^.*[/\\]/, "") || path;
    if (list.status === "ok") {
      const row = list.rows.find((item) => item.absolutePath === path);
      if (row) shown = row.name;
    }
    setNamePrompt({
      title: "Rename",
      value: shown,
      onOk: (value) => {
        runDownloadsRename({
          path,
          typedName: value,
          runDiskOp,
          refreshDownloads,
          setDownloadsSelected,
          setError,
        });
      },
    });
  }, [refreshDownloads, runDiskOp]);

  const openDeleteFolderTreeConfirm = useCallback((folderId: number) => {
    const folder = folders.find((item) => item.id === folderId);
    if (!folder) return;
    const seq = ++deleteStatsSeq.current;
    void api
      .folderDeleteStats(folderId)
      .then((stats) => {
        if (deleteStatsSeq.current !== seq) return;
        setDeleteTreeConfirm({ id: folderId, name: folder.name, stats });
      })
      .catch((err) => {
        if (deleteStatsSeq.current !== seq) return;
        setError(String(err));
      });
  }, [folders]);

  const openDeleteFolderConfirm = useCallback((folderId: number) => {
    const folder = folders.find((item) => item.id === folderId);
    if (!folder) return;
    const seq = ++deleteStatsSeq.current;
    void api
      .folderDeleteStats(folderId)
      .then((stats) => {
        if (deleteStatsSeq.current !== seq) return;
        if (stats.directChildFolders === 0 && stats.directFiles === 0) {
          setDeleteConfirm({ id: folderId, name: folder.name });
        } else {
          setDeleteTreeConfirm({ id: folderId, name: folder.name, stats });
        }
      })
      .catch((err) => {
        if (deleteStatsSeq.current !== seq) return;
        setError(String(err));
      });
  }, [folders]);

  const performDeleteFolder = useCallback((folderId: number, name: string) => {
    void runDiskOp({
      title: `Deleting "${name}"...`,
      cancellable: false,
      success: `Deleted "${name}"`,
      cancelled: "Delete cancelled",
      run: () => api.deleteFolder(folderId),
      after: async () => finishFolderDelete(folderId),
    });
  }, [finishFolderDelete, runDiskOp]);

  const performDeleteFolderTree = useCallback((folderId: number, name: string) => {
    void runDiskOp({
      title: `Deleting "${name}" and contents...`,
      cancellable: true,
      success: `Deleted "${name}" and contents`,
      cancelled: "Delete cancelled",
      run: () => api.deleteFolderTree(folderId),
      after: async () => finishFolderDelete(folderId),
    });
  }, [finishFolderDelete, runDiskOp]);

  const runImportRef = useRef<(paths: string[]) => Promise<void>>(async () => undefined);

  const refreshListsRef = useRef(refreshLists);
  refreshListsRef.current = refreshLists;
  const runImport = useCallback(async (paths: string[]) => {
    if (paths.length === 0) return;
    if (libraryBusy.current) {
      setError(LIBRARY_JOB_BUSY_MESSAGE);
      return;
    }
    libraryBusy.current = true;
    setBusy("Importing…");
    setImporting(true);
    setProgress({ current: 0, total: 0, message: "Counting files…" });
    try {
      const result = await api.importPaths(paths, targetFolderId);
      setImportCreator("");
      setImportTags([]);
      setImportTagText("");
      setSummary(result);
      if (result.importedIds.length === 1) setSelected(result.importedIds);
      // An archive adds a folder named after the zip. The file list comes from
      // the catalog, but the sidebar and grid folders come from this list.
      await reloadTree();
      await refreshLists();
    } catch (err) {
      setError(String(err));
    } finally {
      libraryBusy.current = false;
      setImporting(false);
      setBusy(null);
      setProgress(null);
    }
  }, [refreshLists, reloadTree, targetFolderId]);
  runImportRef.current = runImport;

  const runDownloadsImport = useCallback(async (paths: string[], folderId: number | null): Promise<boolean> => {
    if (paths.length === 0) return false;
    if (libraryBusy.current) {
      setError(LIBRARY_JOB_BUSY_MESSAGE);
      return false;
    }
    libraryBusy.current = true;
    setBusy("Importing…");
    setImporting(true);
    setProgress({ current: 0, total: 0, message: "Counting files…" });
    try {
      const result = await api.importPaths(paths, folderId);
      setSummary(result);
      const next = downloadsImportNavigation(result, folderId);
      if (next.place) {
        setBrowse(next.place);
        await reloadTree();
        await refreshLists(next.place);
        if (next.selectedIds.length > 0) setSelected(next.selectedIds);
      }
      return true;
    } catch (err) {
      setError(String(err));
      return true;
    } finally {
      libraryBusy.current = false;
      setImporting(false);
      setBusy(null);
      setProgress(null);
    }
  }, [refreshLists, reloadTree, setBrowse, setSelected]);

  const openAddToLibrary = useCallback((paths: string[]) => {
    if (paths.length === 0) return;
    setImportCreator("");
    setImportTags([]);
    setImportTagText("");
    setAddToLibraryPaths([...paths]);
  }, []);

  const dialogOpen = Boolean(
    busy || progress || summary || namePrompt || deleteConfirm || deleteTreeConfirm || missingOpen || error || diskDialog || aboutOpen || tagColorOpen || externalProgramsOpen || mcpOpen || lanShareOpen || lanConnectOpen || printersOpen || creatorTarget || dragFailure || printLogTarget || printStatusTarget || printQueueOpen,
  );
  const dialogBlockRef = useRef(false);
  dialogBlockRef.current = Boolean(dialogOpen || folderTagTarget || fileMenu || downloadsMenu);
  const goHistory = useCallback((direction: "back" | "forward") => {
    const exists = (id: number) => foldersRef.current.some((folder) => folder.id === id);
    const next = moveHistory(historyRef.current, direction, exists);
    if (next === historyRef.current) return;
    const moved = !samePlace(historyRef.current.current, next.current);
    historyRef.current = next;
    setHistory(next);
    if (moved) setSelected([]);
  }, [setSelected]);
  useEffect(() => {
    let lastClick = Number.NEGATIVE_INFINITY;
    const onMouse = (event: MouseEvent) => {
      const direction = historyButton(event.button);
      if (!direction) return;
      event.preventDefault();
      if (dialogBlockRef.current) return;
      const now = performance.now();
      if (!acceptHistoryClick(now, lastClick)) return;
      lastClick = now;
      goHistory(direction);
    };
    const onKey = (event: KeyboardEvent) => {
      const direction = historyKey(event);
      if (!direction) return;
      event.preventDefault();
      if (dialogBlockRef.current) return;
      goHistory(direction);
    };
    window.addEventListener("pointerup", onMouse);
    window.addEventListener("mouseup", onMouse);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerup", onMouse);
      window.removeEventListener("mouseup", onMouse);
      window.removeEventListener("keydown", onKey);
    };
  }, [goHistory]);

  const browseKey = browse.type === "folder" ? `folder:${browse.id}` : browse.type;
  const selectedDownloadRow: DownloadRow | null =
    downloadsSelected.length === 1 && downloadsList.status === "ok"
      ? downloadsList.rows.find((row) => row.absolutePath === downloadsSelected[0]) ?? null
      : null;
  const model = {
    theme, setTheme, ready, setReady, settings, setSettings, folders, setFolders, files, setFiles, listTruncated,
    browse, setBrowse, query, setQuery, creator, setCreator, selectedTagIds, setSelectedTagIds,
    selectedTypeIds, setSelectedTypeIds, printFilter, setPrintFilter, printLogTarget, setPrintLogTarget, printStatusTarget, setPrintStatusTarget, printQueueOpen, setPrintQueueOpen, typeCounts, setTypeCounts,
    tagMatch, setTagMatch, sort, setSort, creators, setCreators, creatorOptions, setCreatorOptions, tags, setTags, tagCounts,
    selected, setSelected, missingCount, setMissingCount,
    missingOpen, setMissingOpen, missingFiles, setMissingFiles, chosenRoot, setChosenRoot,
    busy, setBusy, importing, setImporting, progress, setProgress, summary, setSummary,
    importCreator, setImportCreator, importTags, setImportTags, importTagText, setImportTagText,
    folderTagTarget, setFolderTagTarget, creatorTarget, setCreatorTarget, creatorValue, setCreatorValue,
    includeSubfolders, setIncludeSubfolders, creatorFileCount, setCreatorFileCount,
    aboutOpen, setAboutOpen, tagColorOpen, setTagColorOpen, externalProgramsOpen, setExternalProgramsOpen, mcpOpen, setMcpOpen, lanShareOpen, setLanShareOpen, lanConnectOpen, setLanConnectOpen, printersOpen, setPrintersOpen, aboutVersion, setAboutVersion, aboutVersionFailed, setAboutVersionFailed,
    dragFailure, setDragFailure, fileMenu, setFileMenu, sidebarWidth, setSidebarWidth,
    inspectorWidth, setInspectorWidth, inspectorPinned, setInspectorPinned,
    sidebarPinned, setSidebarPinned,
    previewHeight, setPreviewHeight, detailsColumns, setDetailsColumns,
    folderTagInput, setFolderTagInput, folderTagFileCount, setFolderTagFileCount,
    namePrompt, setNamePrompt, deleteConfirm, setDeleteConfirm, deleteTreeConfirm, setDeleteTreeConfirm,
    error, setError, diskDialog, setDiskDialog,
    toast, setToast, dragRef, filesRef, tryStartRef, prefetchRef, dragPrepCache, actions, themeItems, gridItems,
    thumbNonce, setThumbNonce, thumbGeneration, gridScrollRef, dragIconRef, sidebarWidthRef, inspectorWidthRef,
    previewIconsEnabled, setPreviewIconsEnabled, folderExpandHint, setFolderExpandHint, libraryBusy, diskProgress,
    toastTimer, libraryName, targetFolderId, refreshLists, reloadTree, showToast, runDiskOp, onMoveFolder, openNewFolderPrompt,
    openRenameFolderPrompt, openRenameFile, openRenameDownload, openContainingFolder,
    openDeleteFolderConfirm, openDeleteFolderTreeConfirm, performDeleteFolder, performDeleteFolderTree,
    runImportRef, refreshListsRef,
    runImport, dialogOpen, browseKey, onSelect, selectedFile, downloadsList, downloadsTruncated, downloadSort, setDownloadSort,
    downloadsSelected, setDownloadsSelected, downloadsMenu, setDownloadsMenu, refreshDownloads, applyDownloadsFolder, selectedDownloadRow,
    addToLibraryPaths, setAddToLibraryPaths, openAddToLibrary, runDownloadsImport,
  };
  useLibraryChanged({
    ready,
    browse,
    query,
    creator,
    sort,
    foldersRef,
    setFolders,
    setMissingCount,
    setSettings,
    setSidebarWidth,
    setInspectorWidth,
    setInspectorPinned,
    setSidebarPinned,
    setPreviewHeight,
    setDetailsColumns,
    setTheme,
    setHistory,
    setTags,
    setCreators,
    setCreatorOptions,
    setTagCounts,
    setTypeCounts,
    refreshLists,
    refreshDownloads,
    setThumbNonce,
    showToast,
  });
  const drag = useLibraryEffects(model);
  return { ...model, ...drag };
}

export type LibraryModel = ReturnType<typeof useLibrary>;
