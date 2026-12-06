import { Modal } from "./Modal";
import type { LibraryModel } from "../../hooks/useLibrary";

export function DeleteFolderTreeDialog({ app }: { app: LibraryModel }) {
  const { deleteTreeConfirm, setDeleteTreeConfirm, performDeleteFolderTree } = app;
  return (
    <>
      {deleteTreeConfirm ? (
        <Modal>
          <div className="card">
            <h2>Delete folder and everything inside?</h2>
            <p>
              This permanently deletes <strong>{deleteTreeConfirm.name}</strong>,{" "}
              {deleteTreeConfirm.stats.descendantFolders === 1
                ? "1 subfolder"
                : `${deleteTreeConfirm.stats.descendantFolders} subfolders`}
              , and{" "}
              {deleteTreeConfirm.stats.descendantFiles === 1
                ? "1 file"
                : `${deleteTreeConfirm.stats.descendantFiles} files`}
              . Catalogued files go to the Recycle Bin. Any remaining disk contents under this folder are removed.
              This cannot be undone.
            </p>
            <div className="row">
              <button type="button" onClick={() => setDeleteTreeConfirm(null)}>Cancel</button>
              <button
                type="button"
                className="primary"
                onClick={() => {
                  const { id, name } = deleteTreeConfirm;
                  setDeleteTreeConfirm(null);
                  performDeleteFolderTree(id, name);
                }}
              >
                Delete all
              </button>
            </div>
          </div>
        </Modal>
      ) : null}
    </>
  );
}