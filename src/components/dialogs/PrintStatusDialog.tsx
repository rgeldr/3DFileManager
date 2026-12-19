import { useEffect, useState } from "react";
import { api } from "../../api";
import type { LibraryModel } from "../../hooks/useLibrary";
import { PRINT_STATUSES, printStatusLabel } from "../../lib/printStatus";
import { Modal } from "./Modal";

export function PrintStatusDialog({ app }: { app: LibraryModel }) {
  const { printStatusTarget, setPrintStatusTarget, setError, refreshLists } = app;
  const [status, setStatus] = useState("want");

  useEffect(() => {
    if (printStatusTarget) setStatus("want");
  }, [printStatusTarget]);

  if (!printStatusTarget) return null;

  return (
    <Modal>
      <div className="card print-status-dialog">
        <h2>Set print status</h2>
        <p>
          Update <strong>{printStatusTarget.name}</strong>.
        </p>
        <label>
          Status
          <select value={status} onChange={(event) => setStatus(event.target.value)}>
            {PRINT_STATUSES.map((item) => (
              <option key={item} value={item}>
                {printStatusLabel(item)}
              </option>
            ))}
          </select>
        </label>
        <div className="row">
          <button type="button" onClick={() => setPrintStatusTarget(null)}>
            Cancel
          </button>
          <button
            type="button"
            className="primary"
            onClick={() => {
              void (async () => {
                try {
                  for (const fileId of printStatusTarget.fileIds) {
                    await api.setPrintStatus(fileId, status);
                  }
                  setPrintStatusTarget(null);
                  await refreshLists();
                } catch (err) {
                  setError(String(err));
                }
              })();
            }}
          >
            Save
          </button>
        </div>
      </div>
    </Modal>
  );
}
