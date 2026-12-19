import { describe, expect, it } from "vitest";
import type { PrinterListItem, PrinterSnapshot } from "../types";
import {
  formatPrinterProgress,
  formatPrinterRemaining,
  mergePrinterSnapshot,
  printerStatusLabel,
  printerStatusRows,
} from "./printerStatus";

const printer = (id: string, name: string): PrinterListItem => ({
  id,
  name,
  kind: "bambuLan",
  host: "10.0.0.8",
  mqttPort: 8883,
  ftpsPort: 990,
  moonrakerPort: 7125,
  serial: "01ABCDEF",
  certFingerprint: "",
  enabled: true,
  profileNotes: "",
  hasSecret: true,
});

const snapshot = (overrides: Partial<PrinterSnapshot> = {}): PrinterSnapshot => ({
  printerId: "p1",
  connection: "online",
  machineState: "printing",
  jobName: "benchy",
  progressPercent: 40,
  remainingSec: 2700,
  elapsedSec: null,
  nozzleC: 220,
  nozzleTargetC: 220,
  bedC: 55,
  bedTargetC: 55,
  statusMessage: null,
  revision: 2,
  updatedAt: 10,
  ...overrides,
});

describe("printerStatus", () => {
  it("formats remaining time from seconds", () => {
    expect(formatPrinterRemaining(2700)).toBe("45 min");
    expect(formatPrinterRemaining(90)).toBe("1 min");
    expect(formatPrinterRemaining(null)).toBe("");
  });

  it("formats progress only while printing or paused", () => {
    expect(formatPrinterProgress(snapshot())).toBe("40%");
    expect(formatPrinterProgress(snapshot({ machineState: "idle", progressPercent: 40 }))).toBe("");
    expect(formatPrinterProgress(snapshot({ progressPercent: null }))).toBe("");
  });

  it("labels connection and machine state", () => {
    expect(printerStatusLabel(undefined)).toBe("Offline");
    expect(printerStatusLabel(snapshot({ connection: "offline" }))).toBe("Offline");
    expect(printerStatusLabel(snapshot({ machineState: "paused" }))).toBe("Paused");
    expect(printerStatusLabel(snapshot({ machineState: "idle" }))).toBe("Idle");
    expect(printerStatusLabel(snapshot({ connection: "connecting" }))).toBe("Connecting");
    expect(printerStatusLabel(snapshot({ connection: "error" }))).toBe("Error");
    expect(printerStatusLabel(snapshot({ machineState: "preparing" }))).toBe("Preparing");
    expect(printerStatusLabel(snapshot({ machineState: "finished" }))).toBe("Finished");
    expect(printerStatusLabel(snapshot({ machineState: "failed" }))).toBe("Failed");
    expect(printerStatusLabel(snapshot({ machineState: "cancelled" }))).toBe("Cancelled");
    expect(printerStatusLabel(snapshot({ machineState: "unknown" }))).toBe("Online");
    expect(formatPrinterRemaining(12)).toBe("12s");
  });

  it("merges a newer snapshot and ignores an older revision", () => {
    const current = [snapshot({ revision: 2, progressPercent: 40 })];
    const newer = mergePrinterSnapshot(current, snapshot({ revision: 3, progressPercent: 41 }));
    expect(newer[0].progressPercent).toBe(41);
    const stale = mergePrinterSnapshot(newer, snapshot({ revision: 1, progressPercent: 10 }));
    expect(stale[0].progressPercent).toBe(41);
  });

  it("joins printer profiles with live snapshots", () => {
    const rows = printerStatusRows(
      [printer("p1", "A1"), printer("p2", "Spare")],
      [snapshot()],
    );
    expect(rows).toHaveLength(2);
    expect(rows[0].name).toBe("A1");
    expect(rows[0].status).toBe("Printing");
    expect(rows[0].progress).toBe("40%");
    expect(rows[1].status).toBe("Offline");
  });
});
