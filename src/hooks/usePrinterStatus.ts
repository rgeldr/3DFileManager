import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import { mergePrinterSnapshot, printerStatusRows, type PrinterStatusRow } from "../lib/printerStatus";
import type { PrinterListItem, PrinterSnapshot } from "../types";

export function usePrinterStatus(): { rows: PrinterStatusRow[] } {
  const [printers, setPrinters] = useState<PrinterListItem[]>([]);
  const [snapshots, setSnapshots] = useState<PrinterSnapshot[]>([]);

  useEffect(() => {
    let cancelled = false;
    void Promise.all([api.listPrinters(), api.printerSnapshots()])
      .then(([nextPrinters, nextSnapshots]) => {
        if (cancelled) return;
        setPrinters(nextPrinters);
        setSnapshots(nextSnapshots);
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

  return { rows: printerStatusRows(printers, snapshots) };
}
