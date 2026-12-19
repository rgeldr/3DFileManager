import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PrinterListItem, PrinterSnapshot } from "../types";
import { usePrinterStatus } from "./usePrinterStatus";

const listen = vi.fn();
const listPrinters = vi.fn();
const printerSnapshots = vi.fn();

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listen(...args),
}));

vi.mock("../api", () => ({
  api: {
    listPrinters: () => listPrinters(),
    printerSnapshots: () => printerSnapshots(),
  },
}));

afterEach(() => {
  listen.mockReset();
  listPrinters.mockReset();
  printerSnapshots.mockReset();
});

const printer: PrinterListItem = {
  id: "p1",
  name: "A1",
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
};

const snapshot: PrinterSnapshot = {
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
  revision: 1,
  updatedAt: 10,
};

describe("usePrinterStatus", () => {
  it("loads printers and applies printer-status events", async () => {
    let handler: ((event: { payload: PrinterSnapshot }) => void) | undefined;
    listen.mockImplementation(async (_name: string, cb: (event: { payload: PrinterSnapshot }) => void) => {
      handler = cb;
      return () => undefined;
    });
    listPrinters.mockResolvedValue([printer]);
    printerSnapshots.mockResolvedValue([]);
    const { result } = renderHook(() => usePrinterStatus());
    await waitFor(() => expect(result.current.rows).toHaveLength(1));
    expect(result.current.rows[0].status).toBe("Offline");
    act(() => {
      handler?.({ payload: snapshot });
    });
    expect(result.current.rows[0].status).toBe("Printing");
    expect(result.current.rows[0].progress).toBe("40%");
  });

  it("reloads printer profiles when a status event names an unknown printer", async () => {
    let handler: ((event: { payload: PrinterSnapshot }) => void) | undefined;
    listen.mockImplementation(async (_name: string, cb: (event: { payload: PrinterSnapshot }) => void) => {
      handler = cb;
      return () => undefined;
    });
    listPrinters.mockResolvedValueOnce([]).mockResolvedValueOnce([printer]);
    printerSnapshots.mockResolvedValue([]);
    const { result } = renderHook(() => usePrinterStatus());
    await waitFor(() => expect(listPrinters).toHaveBeenCalledTimes(1));
    act(() => {
      handler?.({ payload: snapshot });
    });
    await waitFor(() => expect(result.current.rows).toHaveLength(1));
    expect(result.current.rows[0].name).toBe("A1");
  });
});
