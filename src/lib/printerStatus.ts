import type { PrinterListItem, PrinterSnapshot } from "../types";

export interface PrinterStatusRow {
  id: string;
  name: string;
  status: string;
  progress: string;
  jobName: string;
  remaining: string;
  nozzle: string;
  bed: string;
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

export function mergePrinterSnapshot(
  current: PrinterSnapshot[],
  next: PrinterSnapshot,
): PrinterSnapshot[] {
  const existing = current.find((row) => row.printerId === next.printerId);
  if (existing && existing.revision > next.revision) return current;
  return [...current.filter((row) => row.printerId !== next.printerId), next];
}

export function printerStatusRows(
  printers: PrinterListItem[],
  snapshots: PrinterSnapshot[],
): PrinterStatusRow[] {
  return printers
    .filter((printer) => printer.enabled)
    .map((printer) => {
      const snapshot = snapshots.find((row) => row.printerId === printer.id);
      return {
        id: printer.id,
        name: printer.name,
        status: printerStatusLabel(snapshot),
        progress: formatPrinterProgress(snapshot),
        jobName: snapshot?.jobName ?? "",
        remaining: formatPrinterRemaining(snapshot?.remainingSec ?? null),
        nozzle: formatTemp(snapshot?.nozzleC ?? null, snapshot?.nozzleTargetC ?? null),
        bed: formatTemp(snapshot?.bedC ?? null, snapshot?.bedTargetC ?? null),
      };
    });
}
