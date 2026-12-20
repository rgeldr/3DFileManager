import { useEffect, useRef, useState } from "react";
import { api } from "../../api";
import type { LibraryModel } from "../../hooks/useLibrary";
import {
  composePrintersToPersist,
  defaultPrinterConfig,
  printerKindLabel,
  printersUiAfterPersist,
} from "../../lib/printerForm";
import type { PrinterConfig, PrinterKind, PrinterListItem } from "../../types";
import { Modal } from "./Modal";

function mergeList(items: PrinterListItem[]): PrinterConfig[] {
  return items.map(({ hasSecret: _hasSecret, ...config }) => config);
}

export function PrintersDialog({ app }: { app: LibraryModel }) {
  const { printersOpen, setPrintersOpen, setError, showToast } = app;
  const [printers, setPrinters] = useState<PrinterConfig[]>([]);
  const [hasSecretById, setHasSecretById] = useState<Record<string, boolean>>({});
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [secretDraft, setSecretDraft] = useState("");
  const [testing, setTesting] = useState(false);
  const saved = useRef<PrinterConfig[]>([]);

  const selected = printers.find((p) => p.id === selectedId) ?? null;

  useEffect(() => {
    if (!printersOpen) return;
    let cancelled = false;
    setSecretDraft("");
    void api
      .listPrinters()
      .then((rows) => {
        if (cancelled) return;
        const configs = mergeList(rows);
        saved.current = configs;
        setPrinters(configs);
        setHasSecretById(Object.fromEntries(rows.map((row) => [row.id, row.hasSecret])));
        setSelectedId(configs[0]?.id ?? null);
      })
      .catch((err: unknown) => {
        if (!cancelled) setError(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [printersOpen, setError]);

  const persistForAction = async (
    ui: PrinterConfig[],
    options?: { requireValidSelectedId?: string; savedForCompose?: PrinterConfig[] },
  ): Promise<boolean> => {
    const savedForCompose = options?.savedForCompose ?? saved.current;
    const built = composePrintersToPersist(ui, savedForCompose, options?.requireValidSelectedId);
    if (!built.ok) {
      setError(built.error);
      return false;
    }
    const { toPersist, normalizedUi } = built;
    setPrinters(normalizedUi);

    if (JSON.stringify(toPersist) === JSON.stringify(saved.current)) {
      return true;
    }
    try {
      const stored = await api.setPrinters(toPersist);
      saved.current = stored;
      setPrinters(printersUiAfterPersist(stored, normalizedUi, toPersist));
      return true;
    } catch (e) {
      setError(String(e));
      setPrinters(ui);
      return false;
    }
  };

  const updateSelected = (patch: Partial<PrinterConfig>) => {
    if (!selectedId) return;
    setPrinters((current) =>
      current.map((row) => (row.id === selectedId ? { ...row, ...patch } : row)),
    );
  };

  const addPrinter = (kind: PrinterKind) => {
    const created = defaultPrinterConfig(kind);
    setPrinters((current) => [...current, created]);
    setSelectedId(created.id);
  };

  const removeSelected = () => {
    if (!selectedId) return;
    const id = selectedId;
    const isSaved = saved.current.some((p) => p.id === id);
    if (!isSaved) {
      const next = printers.filter((p) => p.id !== id);
      setPrinters(next);
      setSelectedId(next[0]?.id ?? null);
      return;
    }
    const next = printers.filter((p) => p.id !== id);
    const nextSaved = saved.current.filter((p) => p.id !== id);
    void persistForAction(next, { savedForCompose: nextSaved }).then((ok) => {
      if (!ok) return;
      void api.clearPrinterSecret(id).catch(() => undefined);
      setHasSecretById((prev) => {
        const copy = { ...prev };
        delete copy[id];
        return copy;
      });
      setSelectedId(next[0]?.id ?? null);
    });
  };

  const saveDetails = async () => {
    if (!selected) return;
    const ok = await persistForAction(printers, { requireValidSelectedId: selected.id });
    if (!ok) return;
    if (secretDraft.trim()) {
      try {
        await api.setPrinterSecret(selected.id, secretDraft.trim());
        setHasSecretById((prev) => ({ ...prev, [selected.id]: true }));
        setSecretDraft("");
      } catch (e) {
        setError(String(e));
      }
    }
  };

  const testConnection = async () => {
    if (!selected) return;
    setTesting(true);
    try {
      if (secretDraft.trim()) {
        await api.setPrinterSecret(selected.id, secretDraft.trim());
        setHasSecretById((prev) => ({ ...prev, [selected.id]: true }));
        setSecretDraft("");
      }
      const ok = await persistForAction(printers, { requireValidSelectedId: selected.id });
      if (!ok) return;
      const result = await api.testPrinterConnection(selected.id);
      showToast(result.message);
      const rows = await api.listPrinters();
      const configs = mergeList(rows);
      saved.current = configs;
      setPrinters((current) => {
        const built = composePrintersToPersist(current, configs);
        if (!built.ok) return configs;
        return printersUiAfterPersist(configs, built.normalizedUi, built.toPersist);
      });
    } catch (e) {
      setError(String(e));
    } finally {
      setTesting(false);
    }
  };

  return (
    <>
      {printersOpen ? (
        <Modal>
          <div className="card card-printers">
            <h2>Printers</h2>
            <p className="muted">
              Profiles are stored in printers.json. Access codes and API keys live in Windows Credential
              Manager only.
            </p>
            <div className="printers-dialog">
              <div className="printers-list-pane">
                <button type="button" className="printers-add" onClick={() => addPrinter("bambuLan")}>
                  Add Bambu A1…
                </button>
                <button type="button" className="printers-add" onClick={() => addPrinter("moonraker")}>
                  Add Moonraker…
                </button>
                <ul className="printers-list" role="listbox" aria-label="Printers">
                  {printers.map((printer) => (
                    <li key={printer.id}>
                      <button
                        type="button"
                        role="option"
                        aria-selected={printer.id === selectedId}
                        className={printer.id === selectedId ? "selected" : undefined}
                        onClick={() => setSelectedId(printer.id)}
                      >
                        <span className="printer-row-name">{printer.name}</span>
                        <span className="printer-row-kind">{printerKindLabel(printer.kind)}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
              {selected ? (
                <div className="printers-detail-pane">
                  <label>
                    Name
                    <input
                      value={selected.name}
                      onChange={(e) => updateSelected({ name: e.target.value })}
                    />
                  </label>
                  <label>
                    Host or IP
                    <input
                      value={selected.host}
                      onChange={(e) => updateSelected({ host: e.target.value })}
                    />
                  </label>
                  {selected.kind === "bambuLan" ? (
                    <>
                      <label>
                        Serial number
                        <input
                          value={selected.serial}
                          onChange={(e) => updateSelected({ serial: e.target.value })}
                        />
                      </label>
                      <label>
                        MQTT port
                        <input
                          type="number"
                          value={selected.mqttPort}
                          onChange={(e) =>
                            updateSelected({ mqttPort: Number(e.target.value) || 8883 })
                          }
                        />
                      </label>
                      {selected.certFingerprint ? (
                        <p className="muted">Certificate fingerprint: {selected.certFingerprint}</p>
                      ) : (
                        <p className="muted">
                          The printer certificate fingerprint is saved after the first successful MQTT
                          connection.
                        </p>
                      )}
                    </>
                  ) : (
                    <label>
                      Moonraker port
                      <input
                        type="number"
                        value={selected.moonrakerPort}
                        onChange={(e) =>
                          updateSelected({ moonrakerPort: Number(e.target.value) || 7125 })
                        }
                      />
                    </label>
                  )}
                  <label>
                    Notes
                    <input
                      value={selected.profileNotes}
                      onChange={(e) => updateSelected({ profileNotes: e.target.value })}
                    />
                  </label>
                  <label>
                    Access code or API key
                    <input
                      type="password"
                      autoComplete="off"
                      placeholder={
                        hasSecretById[selected.id]
                          ? "Saved in Windows Credential Manager"
                          : selected.kind === "bambuLan"
                            ? "Required for connection test"
                            : "Optional if this PC is in trusted_clients"
                      }
                      value={secretDraft}
                      onChange={(e) => setSecretDraft(e.target.value)}
                    />
                  </label>
                  <div className="printers-detail-actions">
                    <button type="button" onClick={() => void testConnection()} disabled={testing}>
                      {testing ? "Testing…" : "Test connection"}
                    </button>
                    <button type="button" className="danger" onClick={() => removeSelected()}>
                      Remove
                    </button>
                  </div>
                </div>
              ) : (
                <p className="printers-empty muted">Add a printer to prepare live monitoring.</p>
              )}
            </div>
            <div className="row">
              <button type="button" className="primary" onClick={() => void saveDetails()}>
                Save
              </button>
              <button type="button" onClick={() => setPrintersOpen(false)}>
                Close
              </button>
            </div>
          </div>
        </Modal>
      ) : null}
    </>
  );
}