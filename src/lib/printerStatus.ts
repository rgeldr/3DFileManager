import type { PrinterListItem, PrinterSnapshot } from "../types";

export const PRINTER_POLL_INTERVAL_MS = 15_000;
export const PRINTER_REFRESH_DEBOUNCE_MS = 2_000;
export const PRINTER_STALE_WARN_SEC = 45;
export const PRINTER_STALE_STRONG_SEC = 120;

export interface PrinterStatusRow {
  id: string;
  name: string;
  status: string;
  progress: string;
  jobName: string;
  remaining: string;
  nozzle: string;
  bed: string;
  staleLabel: string;
  staleStrong: boolean;
}

export function formatPrinterRemaining(remainingSec: number | null): string {
  if (remainingSec == null || remainingSec < 0) return "";
  if (remainingSec < 60) return `${remainingSec}s`;
  return `${Math.floor(remainingSec / 60)} min`;
}

export function formatPrinterProgress(snapshot: PrinterSnapshot | undefined): string {
  if (!snapshot || snapshot.progressPercent == null) return "";
  if (snapshot.machineState !== "printing" && snapshot.machineState !== "paused") return "";
  return `${Math.round(snapshot.progressPercent)}%`;
}

export function printerStatusLabel(snapshot: PrinterSnapshot | undefined): string {
  if (!snapshot || snapshot.connection === "offline") return "Offline";
  if (snapshot.connection === "connecting") return "Connecting";
  if (snapshot.connection === "error") return "Error";
  switch (snapshot.machineState) {
    case "idle":
      return "Idle";
    case "preparing":
      return "Preparing";
    case "printing":
      return "Printing";
    case "paused":
      return "Paused";
    case "finished":
      return "Finished";
    case "failed":
      return "Failed";
    case "cancelled":
      return "Cancelled";
    default:
      return "Online";
  }
}

function formatTemp(current: number | null, target: number | null): string {
  if (current == null && target == null) return "";
  const now = current == null ? "—" : `${Math.round(current)}`;
  if (target == null) return `${now} °C`;
  return `${now} / ${Math.round(target)} °C`;
}

export function shouldApplyPrinterSnapshot(existing: PrinterSnapshot | undefined, next: PrinterSnapshot): boolean {
  if (!existing) return true;
  if (next.revision > existing.revision) return true;
  if (next.updatedAt > existing.updatedAt) return true;
  if (next.connection !== existing.connection && next.updatedAt >= existing.updatedAt) return true;
  return false;
}

export function mergePrinterSnapshot(
  current: PrinterSnapshot[],
  next: PrinterSnapshot,
): PrinterSnapshot[] {
  const existing = current.find((row) => row.printerId === next.printerId);
  if (!shouldApplyPrinterSnapshot(existing, next)) return current;
  return [...current.filter((row) => row.printerId !== next.printerId), next];
}

export function applyFetchedPrinterSnapshots(
  current: PrinterSnapshot[],
  fetched: PrinterSnapshot[],
): PrinterSnapshot[] {
  if (fetched.length === 0) return [];
  const ids = new Set(fetched.map((row) => row.printerId));
  let next = current.filter((row) => ids.has(row.printerId));
  for (const row of fetched) {
    next = mergePrinterSnapshot(next, row);
  }
  return next;
}

export function formatSnapshotAge(updatedAtSec: number, nowSec: number): string {
  const age = Math.max(0, nowSec - updatedAtSec);
  if (age < 60) return `${age}s`;
  const minutes = Math.floor(age / 60);
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  return `${hours}h`;
}

export function printerStaleLabel(
  snapshot: PrinterSnapshot | undefined,
  nowSec: number,
): { label: string; strong: boolean } {
  if (!snapshot || snapshot.connection === "offline") {
    return { label: "", strong: false };
  }
  const age = nowSec - snapshot.updatedAt;
  if (age < PRINTER_STALE_WARN_SEC) return { label: "", strong: false };
  const strong = age >= PRINTER_STALE_STRONG_SEC;
  const prefix = strong ? "Try Refresh — " : "";
  return { label: `${prefix}updated ${formatSnapshotAge(snapshot.updatedAt, nowSec)} ago`, strong };
}

export function printerStatusRows(
  printers: PrinterListItem[],
  snapshots: PrinterSnapshot[],
  nowSec: number = Math.floor(Date.now() / 1000),
): PrinterStatusRow[] {
  return printers
    .filter((printer) => printer.enabled)
    .map((printer) => {
      const snapshot = snapshots.find((row) => row.printerId === printer.id);
      const stale = printerStaleLabel(snapshot, nowSec);
      return {
        id: printer.id,
        name: printer.name,
        status: printerStatusLabel(snapshot),
        progress: formatPrinterProgress(snapshot),
        jobName: snapshot?.jobName ?? "",
        remaining: formatPrinterRemaining(snapshot?.remainingSec ?? null),
        nozzle: formatTemp(snapshot?.nozzleC ?? null, snapshot?.nozzleTargetC ?? null),
        bed: formatTemp(snapshot?.bedC ?? null, snapshot?.bedTargetC ?? null),
        staleLabel: stale.label,
        staleStrong: stale.strong,
      };
    });
}