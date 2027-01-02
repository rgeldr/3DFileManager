import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PrinterListItem, PrinterSnapshot } from "../types";
import { PRINTER_POLL_INTERVAL_MS, usePrinterStatus } from "./usePrinterStatus";

const listen = vi.fn();
const listPrinters = vi.fn();
const printerSnapshots = vi.fn();
const refreshPrinterStatus = vi.fn();

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listen(...args),
}));

vi.mock("../api", () => ({
  api: {
    listPrinters: () => listPrinters(),
    printerSnapshots: () => printerSnapshots(),
    refreshPrinterStatus: () => refreshPrinterStatus(),
  },
}));

afterEach(() => {
  cleanup();
  listen.mockReset();
  listPrinters.mockReset();
  printerSnapshots.mockReset();
  refreshPrinterStatus.mockReset();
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

const makeSnapshot = (overrides: Partial<PrinterSnapshot> = {}): PrinterSnapshot => ({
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
  ...overrides,
});

describe("usePrinterStatus", () => {
  it("loads printers and applies printer-status events", async () => {
    let handler: ((event: { payload: PrinterSnapshot }) => void) | undefined;
    listen.mockImplementation(async (_name: string, cb: (event: { payload: PrinterSnapshot }) => void) => {
      handler = cb;
      return () => undefined;
    });
    listPrinters.mockResolvedValue([printer]);
    printerSnapshots.mockResolvedValue([]);
    const { result } = renderHook(() => usePrinterStatus({ pollIntervalMs: 0 }));
    await waitFor(() => expect(result.current.rows).toHaveLength(1));
    expect(result.current.rows[0].status).toBe("Offline");
    act(() => {
      handler?.({ payload: makeSnapshot() });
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
    const { result } = renderHook(() => usePrinterStatus({ pollIntervalMs: 0 }));
    await waitFor(() => expect(listPrinters).toHaveBeenCalledTimes(1));
    act(() => {
      handler?.({ payload: makeSnapshot() });
    });
    await waitFor(() => expect(result.current.rows).toHaveLength(1));
    expect(result.current.rows[0].name).toBe("A1");
  });

  it("re-reads snapshots on the visible poll interval after events stop", async () => {
    vi.useFakeTimers();
  try {
      let handler: ((event: { payload: PrinterSnapshot }) => void) | undefined;
      listen.mockImplementation(async (_name: string, cb: (event: { payload: PrinterSnapshot }) => void) => {
        handler = cb;
        return () => undefined;
      });
      listPrinters.mockResolvedValue([printer]);
      printerSnapshots
        .mockResolvedValueOnce([])
        .mockResolvedValue([
          makeSnapshot({
            revision: 10,
            machineState: "printing",
            jobName: "live.gcode",
            progressPercent: 50,
            updatedAt: 500,
          }),
        ]);
      const { result } = renderHook(() => usePrinterStatus({ pollIntervalMs: PRINTER_POLL_INTERVAL_MS }));
      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(result.current.rows).toHaveLength(1);
      act(() => {
        handler?.({
          payload: makeSnapshot({
            revision: 40,
            machineState: "failed",
            jobName: "stale.gcode",
            progressPercent: null,
            updatedAt: 100,
          }),
        });
      });
      expect(result.current.rows[0].status).toBe("Failed");
      await act(async () => {
        await vi.advanceTimersByTimeAsync(PRINTER_POLL_INTERVAL_MS);
        await Promise.resolve();
      });
      expect(result.current.rows[0].status).toBe("Printing");
      expect(result.current.rows[0].jobName).toBe("live.gcode");
      expect(printerSnapshots.mock.calls.length).toBeGreaterThanOrEqual(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it("debounces manual refresh calls within 2 seconds", async () => {
    listen.mockImplementation(async () => () => undefined);
    listPrinters.mockResolvedValue([printer]);
    printerSnapshots.mockResolvedValue([]);
    refreshPrinterStatus.mockResolvedValue([makeSnapshot()]);
    const { result } = renderHook(() => usePrinterStatus({ pollIntervalMs: 0 }));
    await waitFor(() => expect(result.current.rows).toHaveLength(1));
    await act(async () => {
      void result.current.refresh();
      void result.current.refresh();
      await Promise.resolve();
    });
    expect(refreshPrinterStatus).toHaveBeenCalledTimes(1);
  });

  it("does not poll while the window is hidden and resyncs when visible", async () => {
    vi.useFakeTimers();
    try {
      listen.mockImplementation(async () => () => undefined);
      listPrinters.mockResolvedValue([printer]);
      printerSnapshots.mockResolvedValue([]);
      renderHook(() => usePrinterStatus({ pollIntervalMs: PRINTER_POLL_INTERVAL_MS }));
      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
      });
      const callsAfterMount = printerSnapshots.mock.calls.length;
      Object.defineProperty(document, "hidden", { configurable: true, value: true });
      document.dispatchEvent(new Event("visibilitychange"));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(PRINTER_POLL_INTERVAL_MS);
      });
      expect(printerSnapshots.mock.calls.length).toBe(callsAfterMount);
      Object.defineProperty(document, "hidden", { configurable: true, value: false });
      document.dispatchEvent(new Event("visibilitychange"));
      await act(async () => {
        await Promise.resolve();
      });
      expect(printerSnapshots.mock.calls.length).toBeGreaterThan(callsAfterMount);
    } finally {
      Object.defineProperty(document, "hidden", { configurable: true, value: false });
      vi.useRealTimers();
    }
  });

  it("keeps a newer event when the initial snapshot fetch is stale", async () => {
    let handler: ((event: { payload: PrinterSnapshot }) => void) | undefined;
    let resolveSnapshots: ((rows: PrinterSnapshot[]) => void) | undefined;
    listen.mockImplementation(async (_name: string, cb: (event: { payload: PrinterSnapshot }) => void) => {
      handler = cb;
      return () => undefined;
    });
    listPrinters.mockResolvedValue([printer]);
    printerSnapshots.mockImplementation(
      () =>
        new Promise<PrinterSnapshot[]>((resolve) => {
          resolveSnapshots = resolve;
        }),
    );
    const { result } = renderHook(() => usePrinterStatus({ pollIntervalMs: 0 }));
    await waitFor(() => expect(handler).toBeTypeOf("function"));
    act(() => {
      handler?.({
        payload: makeSnapshot({
          revision: 40,
          machineState: "printing",
          jobName: "live.gcode",
          updatedAt: 200,
        }),
      });
    });
    await act(async () => {
      resolveSnapshots?.([
        makeSnapshot({
          revision: 12,
          machineState: "failed",
          jobName: "stale.gcode",
          updatedAt: 100,
        }),
      ]);
      await Promise.resolve();
    });
    await waitFor(() => expect(result.current.rows).toHaveLength(1));
    expect(result.current.rows[0].status).toBe("Printing");
    expect(result.current.rows[0].jobName).toBe("live.gcode");
  });

  it("resyncs snapshots when the window gains focus", async () => {
    listen.mockImplementation(async () => () => undefined);
    listPrinters.mockResolvedValue([printer]);
    printerSnapshots.mockResolvedValue([]);
    renderHook(() => usePrinterStatus({ pollIntervalMs: 0 }));
    await waitFor(() => expect(printerSnapshots).toHaveBeenCalledTimes(1));
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
      await Promise.resolve();
    });
    await waitFor(() => expect(printerSnapshots.mock.calls.length).toBeGreaterThan(1));
  });

  it("ignores a failed initial printer load", async () => {
    listen.mockImplementation(async () => () => undefined);
    listPrinters.mockRejectedValue(new Error("offline"));
    printerSnapshots.mockRejectedValue(new Error("offline"));
    const { result } = renderHook(() => usePrinterStatus({ pollIntervalMs: 0 }));
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(result.current.rows).toEqual([]);
  });

  it("debounces focus and visibility resync within 500ms", async () => {
    listen.mockImplementation(async () => () => undefined);
    listPrinters.mockResolvedValue([printer]);
    printerSnapshots.mockResolvedValue([]);
    renderHook(() => usePrinterStatus({ pollIntervalMs: 0 }));
    await waitFor(() => expect(printerSnapshots).toHaveBeenCalledTimes(1));
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
      window.dispatchEvent(new Event("focus"));
      await Promise.resolve();
    });
    await waitFor(() => expect(printerSnapshots.mock.calls.length).toBe(2));
  });

  it("stops listening when the hook unmounts", async () => {
    const stop = vi.fn();
    listen.mockImplementation(async () => stop);
    listPrinters.mockResolvedValue([printer]);
    printerSnapshots.mockResolvedValue([]);
    const { unmount } = renderHook(() => usePrinterStatus({ pollIntervalMs: 0 }));
    await waitFor(() => expect(listPrinters).toHaveBeenCalled());
    unmount();
    await waitFor(() => expect(stop).toHaveBeenCalled());
  });

  it("surfaces refresh failures to the caller", async () => {
    listen.mockImplementation(async () => () => undefined);
    listPrinters.mockResolvedValue([printer]);
    printerSnapshots.mockResolvedValue([]);
    refreshPrinterStatus.mockRejectedValue(new Error("refresh failed"));
    const { result } = renderHook(() => usePrinterStatus({ pollIntervalMs: 0 }));
    await waitFor(() => expect(result.current.rows).toHaveLength(1));
    await expect(result.current.refresh()).rejects.toThrow("refresh failed");
    expect(result.current.refreshing).toBe(false);
  });
});
