import type { LibraryModel } from "../../hooks/useLibrary";
import { createPortal } from "react-dom";
import { api } from "../../api";

export function FileContextMenu({ app }: { app: LibraryModel }) {
  const {
    fileMenu, setFileMenu, setError, selected, files, settings, setExternalProgramsOpen,
    setCreatorTarget, setCreatorValue, setFolderTagTarget, setFolderTagInput, openRenameFile,
    setPrintStatusTarget, setPrintLogTarget,
    runDiskOp, setSelected, refreshLists,
  } = app;
  const programs = settings?.externalPrograms ?? [];
  const selectionTarget = (fileId: number) => {
    const fileIds = selected.includes(fileId) ? selected : [fileId];
    const name =
      fileIds.length === 1
        ? files.find((file) => file.id === fileIds[0])?.sortName ?? "1 file"
        : `${fileIds.length} selected files`;
    return { folderId: null, name, fileIds };
  };
  return (
    <>
      {fileMenu
        ? createPortal(
            <div className="file-context-menu" style={{ left: fileMenu.x, top: fileMenu.y }} role="menu">
              <div
                className="menu-branch"
                onMouseEnter={(event) => {
                  const submenu = event.currentTarget.querySelector<HTMLElement>(".menu-submenu");
                  if (!submenu) return;
                  const right = event.currentTarget.getBoundingClientRect().right;
                  const width = submenu.offsetWidth || submenu.scrollWidth || 180;
                  submenu.classList.toggle("flip", right + width > window.innerWidth - 8);
                }}
              >
                <button type="button" role="menuitem" aria-haspopup="menu">
                  Open in…
                </button>
                <div className="menu-submenu" role="menu">
                  {programs.length === 0 ? (
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        setFileMenu(null);
                        setExternalProgramsOpen(true);
                      }}
                    >
                      Configure programs…
                    </button>
                  ) : (
                    programs.map((program) => (
                      <button
                        key={program.id}
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          const fileId = fileMenu.fileId;
                          setFileMenu(null);
                          void api.openInProgram(fileId, program.id).catch((err) => setError(String(err)));
                        }}
                      >
                        {program.name}
                      </button>
                    ))
                  )}
                </div>
              </div>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  const fileId = fileMenu.fileId;
                  setFileMenu(null);
                  void api.revealFile(fileId).catch((err) => setError(String(err)));
                }}
              >
                Show in Explorer
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  const fileId = fileMenu.fileId;
                  setFileMenu(null);
                  openRenameFile(fileId);
                }}
              >
                Rename
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  const target = selectionTarget(fileMenu.fileId);
                  const ids = target.fileIds;
                  const title = ids.length === 1 ? `Duplicating "${target.name}"...` : `Duplicating ${ids.length} files...`;
                  const success = ids.length === 1 ? "Duplicated 1 file" : `Duplicated ${ids.length} files`;
                  setFileMenu(null);
                  let created: number[] = [];
                  let failures: string[] = [];
                  void runDiskOp({
                    title,
                    cancellable: true,
                    success,
                    cancelled: "Duplicate cancelled",
                    run: async () => {
                      const outcome = await api.duplicateFiles(ids);
                      created = outcome.ids;
                      failures = outcome.failed;
                      if (!outcome.cancelled && outcome.ids.length === 0 && outcome.failed.length > 0) {
                        throw new Error(outcome.failed.join("\n"));
                      }
                      return outcome;
                    },
                    after: async () => {
                      if (created.length > 0) setSelected(created);
                      await refreshLists();
                      if (failures.length > 0) setError(failures.join("\n"));
                    },
                  });
                }}
              >
                Duplicate
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  const target = selectionTarget(fileMenu.fileId);
                  setFileMenu(null);
                  setCreatorValue("");
                  setCreatorTarget(target);
                }}
              >
                Set Creator…
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  const target = selectionTarget(fileMenu.fileId);
                  setFileMenu(null);
                  setFolderTagInput("");
                  setFolderTagTarget(target);
                }}
              >
                Add tags…
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  const target = selectionTarget(fileMenu.fileId);
                  setFileMenu(null);
                  setPrintStatusTarget({ fileIds: target.fileIds ?? [], name: target.name });
                }}
              >
                Set print status…
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  const target = selectionTarget(fileMenu.fileId);
                  setFileMenu(null);
                  setPrintLogTarget({ fileIds: target.fileIds ?? [], name: target.name });
                }}
              >
                Log print…
              </button>
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
