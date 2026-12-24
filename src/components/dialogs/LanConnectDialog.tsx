import { useEffect, useState } from "react";
import { api } from "../../api";
import type { LibraryModel } from "../../hooks/useLibrary";
import type { DiscoveredLanHost } from "../../types";
import { Modal } from "./Modal";

export function LanConnectDialog({ app }: { app: LibraryModel }) {
  const { lanConnectOpen, setLanConnectOpen, setError, reloadTree, setReady, setSettings, setFolders, setMissingCount, refreshLists } = app;
  const [hosts, setHosts] = useState<DiscoveredLanHost[]>([]);
  const [manualHost, setManualHost] = useState("");
  const [port, setPort] = useState("17341");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!lanConnectOpen) return;
    let cancelled = false;
    void api
      .discoverLanHosts()
      .then((found) => {
        if (!cancelled) setHosts(found);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [lanConnectOpen]);

  const connect = async (host: string, hostPort: number, displayName: string) => {
    setBusy(true);
    try {
      const boot = await api.connectLanLibrary(host, hostPort, displayName);
      setSettings(boot.settings);
      setFolders(boot.folders);
      setMissingCount(boot.missingCount);
      setReady(true);
      await refreshLists();
      await reloadTree();
      setLanConnectOpen(false);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const connectManual = () => {
    const parsedPort = Number(port);
    if (!manualHost.trim() || !Number.isInteger(parsedPort)) {
      setError("Enter a valid IPv4 address and port.");
      return;
    }
    void connect(manualHost.trim(), parsedPort, manualHost.trim());
  };

  return (
    <>
      {lanConnectOpen ? (
        <Modal>
          <div className="card">
          <h2>Connect to library on network</h2>
          <p>No pairing code. After you click Connect, approve this PC on the host.</p>
          <h3>Discovered hosts</h3>
          {hosts.length === 0 ? <p>No hosts found yet. You can type the host IPv4 below.</p> : null}
          <ul>
            {hosts.map((host) => (
              <li key={`${host.host}:${host.port}`}>
                {host.name} — {host.host}:{host.port}{" "}
                <button type="button" disabled={busy} onClick={() => void connect(host.host, host.port, host.name)}>
                  Connect
                </button>
              </li>
            ))}
          </ul>
          <h3>Manual address</h3>
          <label>
            IPv4{" "}
            <input value={manualHost} onChange={(e) => setManualHost(e.target.value)} placeholder="192.168.1.10" />
          </label>
          <label>
            Port <input value={port} onChange={(e) => setPort(e.target.value)} />
          </label>
          <button type="button" disabled={busy} onClick={connectManual}>
            Connect
          </button>
          <button type="button" onClick={() => setLanConnectOpen(false)}>
            Close
          </button>
          </div>
        </Modal>
      ) : null}
    </>
  );
}