import { useEffect, useState } from "react";
import { api } from "../../api";
import type { LibraryModel } from "../../hooks/useLibrary";
import { Modal } from "./Modal";

export function localInputValue(date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function PrintLogDialog({ app }: { app: LibraryModel }) {
  const { printLogTarget, setPrintLogTarget, setError, refreshLists } = app;
  const [outcome, setOutcome] = useState("printed");
  const [quantity, setQuantity] = useState("1");
  const [when, setWhen] = useState(localInputValue);
  const [material, setMaterial] = useState("");
  const [printer, setPrinter] = useState("");
  const [notes, setNotes] = useState("");
  const [duration, setDuration] = useState("");

  useEffect(() => {
    if (!printLogTarget) return;
    setOutcome("printed");
    setQuantity("1");
    setWhen(localInputValue());
    setMaterial("");
    setPrinter("");
    setNotes("");
    setDuration("");
  }, [printLogTarget]);

  if (!printLogTarget) return null;
  const fileIds = printLogTarget.fileIds;

  return (
    <Modal>
      <div className="card print-log-dialog">
        <h2>Log print</h2>
        <p>
          Record a print for <strong>{printLogTarget.name}</strong>.
        </p>
        <label>
          Outcome
          <select value={outcome} onChange={(event) => setOutcome(event.target.value)}>
            <option value="printed">Printed</option>
            <option value="failed">Failed</option>
            <option value="cancelled">Cancelled</option>
          </select>
        </label>
        <label>
          Quantity
          <input
            type="number"
            min={1}
            value={quantity}
            onChange={(event) => setQuantity(event.target.value)}
          />
        </label>
        <label>
          When
          <input type="datetime-local" value={when} onChange={(event) => setWhen(event.target.value)} />
        </label>
        <label>
          Material
          <input value={material} onChange={(event) => setMaterial(event.target.value)} />
        </label>
        <label>
          Printer
          <input value={printer} onChange={(event) => setPrinter(event.target.value)} />
        </label>
        <label>
          Duration (seconds)
          <input
            type="number"
            min={0}
            value={duration}
            onChange={(event) => setDuration(event.target.value)}
          />
        </label>
        <label>
          Notes
          <textarea rows={3} value={notes} onChange={(event) => setNotes(event.target.value)} />
        </label>
        <div className="row">
          <button type="button" onClick={() => setPrintLogTarget(null)}>
            Cancel
          </button>
          <button
            type="button"
            className="primary"
            onClick={() => {
              const qty = Number(quantity);
              const printedAt = Math.floor(new Date(when).getTime() / 1000);
              const durationSecs = duration.trim() === "" ? null : Number(duration);
              if (!Number.isInteger(qty) || qty < 1 || !Number.isFinite(printedAt)) {
                setError("Enter a quantity of at least 1 and a valid date.");
                return;
              }
              if (durationSecs != null && (!Number.isInteger(durationSecs) || durationSecs < 0)) {
                setError("Duration must be a whole number of seconds, zero or greater.");
                return;
              }
              void (async () => {
                try {
                  for (const fileId of fileIds) {
                    await api.logPrintEvent({
                      fileId,
                      printedAt,
                      outcome,
                      quantity: qty,
                      notes,
                      material,
                      printer,
                      durationSecs,
                    });
                  }
                  setPrintLogTarget(null);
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
