import { describe, expect, it } from "vitest";
import type { PrinterListItem, PrinterSnapshot } from "../types";
import {
  formatPrinterProgress,
  formatPrinterRemaining,
  formatSnapshotAge,
  mergePrinterSnapshot,
  shouldApplyPrinterSnapshot,
  printerStatusLabel,
  printerStatusRows,
  printerStaleLabel,
  applyFetchedPrinterSnapshots,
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

  it("ignores an older revision with an older updatedAt", () => {
    const current = [snapshot({ revision: 5, updatedAt: 200, jobName: "live.gcode" })];
    const older = mergePrinterSnapshot(
      current,
      snapshot({ revision: 4, updatedAt: 100, jobName: "old.gcode" }),
    );
    expect(older[0].jobName).toBe("live.gcode");
  });

  it("applies a connection change when updatedAt is equal", () => {
    const current = [snapshot({ revision: 5, connection: "online", updatedAt: 100 })];
    const offline = mergePrinterSnapshot(
      current,
      snapshot({ revision: 4, connection: "offline", machineState: "unknown", updatedAt: 100 }),
    );
    expect(offline[0].connection).toBe("offline");
  });

  it("applies a snapshot only when revision, updatedAt, or connection is newer", () => {
    const existing = snapshot({ revision: 5, updatedAt: 200, connection: "online" });
    expect(shouldApplyPrinterSnapshot(undefined, existing)).toBe(true);
    expect(shouldApplyPrinterSnapshot(existing, snapshot({ revision: 6, updatedAt: 200 }))).toBe(true);
    expect(shouldApplyPrinterSnapshot(existing, snapshot({ revision: 4, updatedAt: 201 }))).toBe(true);
    expect(
      shouldApplyPrinterSnapshot(
        existing,
        snapshot({ revision: 4, updatedAt: 200, connection: "offline" }),
      ),
    ).toBe(true);
    expect(
      shouldApplyPrinterSnapshot(
        existing,
        snapshot({ revision: 4, updatedAt: 100, machineState: "failed" }),
      ),
    ).toBe(false);
  });

  it("ignores a machine-state change that is older by revision and updatedAt", () => {
    const current = [
      snapshot({ revision: 5, machineState: "printing", updatedAt: 200, jobName: "live.gcode" }),
    ];
    const delayed = mergePrinterSnapshot(
      current,
      snapshot({ revision: 4, machineState: "failed", updatedAt: 100, jobName: "old.gcode" }),
    );
    expect(delayed[0].machineState).toBe("printing");
    expect(delayed[0].jobName).toBe("live.gcode");
  });

  it("replaces a failed row when a post-reconnect print snapshot has lower revision but newer updatedAt", () => {
    const failedJob = "ECC_0.4_Keyboard-Mount-2_CCSD PLA MAX_0.2_2h19m.gcode";
    const newJob = "ECC_0.4_Keyboard-Mount-2_E-PLA_0.24_2h19m.gcode";
    const current = [
      snapshot({
        revision: 40,
        machineState: "failed",
        jobName: failedJob,
        progressPercent: null,
        nozzleC: 68,
        nozzleTargetC: 0,
        bedC: 36,
        bedTargetC: 0,
        updatedAt: 100,
      }),
    ];
    const afterReconnect = snapshot({
      revision: 1,
      machineState: "printing",
      jobName: newJob,
      progressPercent: 50,
      nozzleC: 220,
      nozzleTargetC: 220,
      bedC: 45,
      bedTargetC: 45,
      updatedAt: 200,
    });
    const merged = mergePrinterSnapshot(current, afterReconnect);
    expect(merged[0].machineState).toBe("printing");
    expect(merged[0].jobName).toBe(newJob);
    expect(merged[0].nozzleC).toBe(220);
  });

  it("applies offline snapshots with revision 0 when updatedAt is newer", () => {
    const current = [snapshot({ revision: 40, machineState: "printing", updatedAt: 100 })];
    const offline = snapshot({
      revision: 0,
      connection: "offline",
      machineState: "unknown",
      jobName: "",
      progressPercent: null,
      updatedAt: 150,
    });
    const merged = mergePrinterSnapshot(current, offline);
    expect(merged[0].connection).toBe("offline");
    expect(printerStatusLabel(merged[0])).toBe("Offline");
  });

  it("formats snapshot age for seconds, minutes, and hours", () => {
    expect(formatSnapshotAge(100, 112)).toBe("12s");
    expect(formatSnapshotAge(100, 220)).toBe("2m");
    expect(formatSnapshotAge(100, 100 + 3_600)).toBe("1h");
  });

  it("marks stale rows after 45 seconds online", () => {
    const now = 1_000;
    expect(printerStaleLabel(snapshot({ updatedAt: now - 20 }), now).label).toBe("");
    expect(printerStaleLabel(snapshot({ connection: "offline", updatedAt: now - 200 }), now).label).toBe(
      "",
    );
    const stale = printerStaleLabel(snapshot({ updatedAt: now - 50 }), now);
    expect(stale.label).toContain("updated");
    expect(stale.strong).toBe(false);
    const strong = printerStaleLabel(snapshot({ updatedAt: now - 130 }), now);
    expect(strong.strong).toBe(true);
    expect(strong.label).toContain("Try Refresh");
  });

  it("keeps a newer event when a poll returns an older fetched snapshot", () => {
    const current = [snapshot({ revision: 12, machineState: "printing", jobName: "live.gcode", updatedAt: 200 })];
    const fetched = [snapshot({ revision: 4, machineState: "failed", jobName: "old.gcode", updatedAt: 100 })];
    const next = applyFetchedPrinterSnapshots(current, fetched);
    expect(next[0].jobName).toBe("live.gcode");
    expect(applyFetchedPrinterSnapshots(current, [])).toEqual([]);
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
