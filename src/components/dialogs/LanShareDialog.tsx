import { useEffect, useState } from "react";
import { api } from "../../api";
import type { LibraryModel } from "../../hooks/useLibrary";
import type { LanShareStatus, PairedLanClient } from "../../types";
import { Modal } from "./Modal";

export function LanShareDialog({ app }: { app: LibraryModel }) {
  const { lanShareOpen, setLanShareOpen, setError, setSettings } = app;
  const [status, setStatus] = useState<LanShareStatus | null>(null);
  const [clients, setClients] = useState<PairedLanClient[]>([]);
  const [busy, setBusy] = useState(false);

  const refresh = async () => {
    const [next, paired] = await Promise.all([api.getLanShareStatus(), api.listLanClients()]);
    setStatus(next);
    setClients(paired);
  };

  useEffect(() => {
    if (!lanShareOpen) return;
    let cancelled = false;
    setBusy(true);
    void refresh()
      .catch((err: unknown) => {
        if (!cancelled) setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setBusy(false);
      });
    const timer = window.setInterval(() => {
      void refresh().catch(() => undefined);
    }, 2000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [lanShareOpen, setError]);

  const toggle = async (enabled: boolean) => {
    setBusy(true);
    try {
      const next = await api.setLanShareEnabled(enabled);
      setStatus(next);
      setSettings((current) =>
        current ? { ...current, enableLanShare: next.enabled, lanPort: next.port } : current,
      );
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const respond = async (requestId: string, allow: boolean) => {
    setBusy(true);
    try {
      if (allow) await api.allowLanPair(requestId);
      else await api.denyLanPair(requestId);
      await refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      {lanShareOpen ? (
        <Modal>
          <div className="card">
          <h2>Share library on local network</h2>
          {status ? (
            <>
              <p>Port {status.port}. HTTP only — trusted LAN or VPN.</p>
              <label>
                <input
                  type="checkbox"
                  checked={status.enabled}
                  disabled={busy}
                  onChange={(e) => void toggle(e.target.checked)}
                />{" "}
                Share while this app is open
              </label>
              {status.error ? <p className="error">{status.error}</p> : null}
              <ul>
                {status.addresses.map((row) => (
                  <li key={`${row.host}:${row.port}`}>
                    {row.host}:{row.port} ({row.kind})
                  </li>
                ))}
              </ul>
              {status.pendingPair ? (
                <div className="lan-pending-pair">
                  <p>
                    Allow <strong>{status.pendingPair.clientName}</strong> ({status.pendingPair.clientAddress}) to use
                    this library?
                  </p>
                  <button type="button" disabled={busy} onClick={() => void respond(status.pendingPair!.requestId, true)}>
                    Allow
                  </button>
                  <button type="button" disabled={busy} onClick={() => void respond(status.pendingPair!.requestId, false)}>
                    Deny
                  </button>
                </div>
              ) : null}
              {clients.length > 0 ? (
                <>
                  <h3>Paired clients</h3>
                  <ul>
                    {clients.map((client) => (
                      <li key={client.id}>
                        {client.name} ({client.address}){" "}
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => void api.forgetLanClient(client.id).then(refresh).catch((err) => setError(String(err)))}
                        >
                          Forget
                        </button>
                      </li>
                    ))}
                  </ul>
                </>
              ) : null}
            </>
          ) : (
            <p>{busy ? "Loading…" : "No status"}</p>
          )}
          <button type="button" onClick={() => setLanShareOpen(false)}>
            Close
          </button>
          </div>
        </Modal>
      ) : null}
    </>
  );
}