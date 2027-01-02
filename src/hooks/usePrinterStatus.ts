import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import {
  mergePrinterSnapshot,
  PRINTER_POLL_INTERVAL_MS,
  PRINTER_REFRESH_DEBOUNCE_MS,
  printerStatusRows,
  applyFetchedPrinterSnapshots,
  type PrinterStatusRow,
} from "../lib/printerStatus";

export { PRINTER_POLL_INTERVAL_MS } from "../lib/printerStatus";
import type { PrinterListItem, PrinterSnapshot } from "../types";

export type PrinterStatusOptions = {
  /** Omit or set ≤0 to disable background polling (tests). */
  pollIntervalMs?: number;
};

export function usePrinterStatus(options: PrinterStatusOptions = {}): {
  rows: PrinterStatusRow[];
  refresh: () => Promise<void>;
  refreshing: boolean;
} {
  const pollIntervalMs = options.pollIntervalMs ?? PRINTER_POLL_INTERVAL_MS;
  const [printers, setPrinters] = useState<PrinterListItem[]>([]);
  const [snapshots, setSnapshots] = useState<PrinterSnapshot[]>([]);
  const [refreshing, setRefreshing] = useState(false);
  const [tick, setTick] = useState(0);
  const refreshInFlight = useRef<Promise<void> | null>(null);
  const lastRefreshMs = useRef(0);
  const lastVisibleSyncMs = useRef(0);
  const visibleRef = useRef(typeof document !== "undefined" ? !document.hidden : true);

  const syncFromBackend = useCallback(async (queryLive: boolean) => {
    const [nextPrinters, nextSnapshots] = await Promise.all([
      api.listPrinters(),
      queryLive ? api.refreshPrinterStatus() : api.printerSnapshots(),
    ]);
    setPrinters(nextPrinters);
    setSnapshots((current) => applyFetchedPrinterSnapshots(current, nextSnapshots));
    setTick((value) => value + 1);
  }, []);

  const refresh = useCallback(async () => {
    if (refreshInFlight.current) {
      await refreshInFlight.current;
      return;
    }
    const now = Date.now();
    if (now - lastRefreshMs.current < PRINTER_REFRESH_DEBOUNCE_MS) return;
    lastRefreshMs.current = now;
    const job = (async () => {
      setRefreshing(true);
      try {
        await syncFromBackend(true);
      } finally {
        setRefreshing(false);
        refreshInFlight.current = null;
      }
    })();
    refreshInFlight.current = job;
    await job;
  }, [syncFromBackend]);

  useEffect(() => {
    let cancelled = false;
    void Promise.all([api.listPrinters(), api.printerSnapshots()])
      .then(([nextPrinters, nextSnapshots]) => {
        if (cancelled) return;
        setPrinters(nextPrinters);
        setSnapshots((current) => {
          let merged = current;
          for (const row of nextSnapshots) {
            merged = mergePrinterSnapshot(merged, row);
          }
          if (merged.length === 0) return nextSnapshots;
          return merged;
        });
      })
      .catch(() => undefined);
    const unlisten = listen<PrinterSnapshot>("printer-status", (event) => {
      setSnapshots((current) => mergePrinterSnapshot(current, event.payload));
      setPrinters((current) => {
        if (current.some((row) => row.id === event.payload.printerId)) return current;
        void api.listPrinters().then((rows) => {
          if (!cancelled) setPrinters(rows);
        });
        return current;
      });
    });
    return () => {
      cancelled = true;
      void unlisten.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    const resyncVisible = () => {
      const now = Date.now();
      if (now - lastVisibleSyncMs.current < 500) return;
      lastVisibleSyncMs.current = now;
      void syncFromBackend(false).catch(() => undefined);
    };
    const onVisibility = () => {
      visibleRef.current = !document.hidden;
      if (!document.hidden) resyncVisible();
    };
    const onFocus = () => {
      if (visibleRef.current) resyncVisible();
    };
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("focus", onFocus);
    let interval = 0;
    if (pollIntervalMs > 0) {
      interval = window.setInterval(() => {
        if (!visibleRef.current || document.hidden) return;
        void syncFromBackend(false).catch(() => undefined);
      }, pollIntervalMs);
    }
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("focus", onFocus);
      if (interval) window.clearInterval(interval);
    };
  }, [pollIntervalMs, syncFromBackend]);

  useEffect(() => {
    const ageTimer = window.setInterval(() => {
      setTick((value) => value + 1);
    }, 5_000);
    return () => window.clearInterval(ageTimer);
  }, []);

  const rows = useMemo(
    () => printerStatusRows(printers, snapshots),
    [printers, snapshots, tick],
  );
  return {
    rows,
    refresh,
    refreshing,
  };
}