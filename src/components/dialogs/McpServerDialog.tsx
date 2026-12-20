import { useEffect, useRef, useState } from "react";
import { api } from "../../api";
import type { LibraryModel } from "../../hooks/useLibrary";
import type { McpStatus } from "../../types";
import { Modal } from "./Modal";

export function buildMcpClipboardText(status: McpStatus): string {
  return status.clientConfigJson;
}

export function McpServerDialog({ app }: { app: LibraryModel }) {
  const { mcpOpen, setMcpOpen, setError, setSettings } = app;
  const [status, setStatus] = useState<McpStatus | null>(null);
  const [portDraft, setPortDraft] = useState("17340");
  const [busy, setBusy] = useState(false);
  const saved = useRef<McpStatus | null>(null);

  useEffect(() => {
    if (!mcpOpen) return;
    let cancelled = false;
    setStatus(null);
    setBusy(true);
    void api
      .getMcpStatus()
      .then((value) => {
        if (cancelled) return;
        saved.current = value;
        setStatus(value);
        setPortDraft(String(value.port));
      })
      .catch((err: unknown) => {
        if (!cancelled) setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setBusy(false);
      });
    return () => {
      cancelled = true;
    };
  }, [mcpOpen, setError]);

  const applyEnabled = async (enabled: boolean) => {
    setBusy(true);
    try {
      const next = await api.setMcpEnabled(enabled);
      saved.current = next;
      setStatus(next);
      setSettings((current) =>
        current ? { ...current, enableMcpServer: next.enabled, mcpPort: next.port } : current,
      );
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const applyPort = async () => {
    const parsed = Number(portDraft);
    if (!Number.isInteger(parsed) || parsed < 1 || parsed > 65535) {
      setError("Port must be an integer between 1 and 65535.");
      return;
    }
    setBusy(true);
    try {
      const next = await api.setMcpPort(parsed);
      saved.current = next;
      setStatus(next);
      setPortDraft(String(next.port));
      setSettings((current) => (current ? { ...current, mcpPort: next.port } : current));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const copyConfig = async () => {
    if (!status) return;
    try {
      await navigator.clipboard.writeText(buildMcpClipboardText(status));
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <>
      {mcpOpen ? (
        <Modal>
          <div className="card mcp-dialog">
            <h2>MCP Server</h2>
            <p className="mcp-warning">
              Experimental. The MCP server listens on loopback only. Any local process can read and change tags and
              metadata when this is enabled.
            </p>
            <label className="mcp-row">
              <input
                type="checkbox"
                checked={status?.enabled ?? false}
                disabled={busy || !status}
                onChange={(e) => void applyEnabled(e.target.checked)}
              />
              Enable MCP server
            </label>
            <label className="mcp-row">
              Port
              <input
                type="number"
                min={1}
                max={65535}
                value={portDraft}
                disabled={busy}
                onChange={(e) => setPortDraft(e.target.value)}
                onBlur={() => void applyPort()}
              />
            </label>
            {status ? (
              <>
                <p>
                  Status:{" "}
                  {status.running ? (
                    <span className="mcp-ok">Running on 127.0.0.1:{status.port}</span>
                  ) : status.enabled ? (
                    <span className="mcp-error">Not running{status.error ? ` (${status.error})` : ""}</span>
                  ) : (
                    <span>Off</span>
                  )}
                </p>
                <label className="mcp-config-label">Cursor configuration</label>
                <textarea className="mcp-config" readOnly rows={8} value={status.clientConfigJson} />
                <div className="mcp-actions">
                  <button type="button" disabled={busy} onClick={() => void copyConfig()}>
                    Copy JSON
                  </button>
                  <button type="button" className="primary" disabled={busy} onClick={() => setMcpOpen(false)}>
                    Close
                  </button>
                </div>
              </>
            ) : (
              <p>Loading…</p>
            )}
          </div>
        </Modal>
      ) : null}
    </>
  );
}