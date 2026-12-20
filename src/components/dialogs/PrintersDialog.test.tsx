import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { LibraryModel } from "../../hooks/useLibrary";
import type { PrinterConfig, PrinterListItem } from "../../types";
import { PrintersDialog } from "./PrintersDialog";
import { defaultPrinterConfig, validatePrinterDraft } from "../../lib/printerForm";

const listPrinters = vi.fn<() => Promise<PrinterListItem[]>>();
const setPrinters = vi.fn<(printers: PrinterConfig[]) => Promise<PrinterConfig[]>>();
const setPrinterSecret = vi.fn<(id: string, secret: string) => Promise<void>>();
const clearPrinterSecret = vi.fn<(id: string) => Promise<void>>();
const testPrinterConnection = vi.fn<(id: string) => Promise<{ ok: boolean; message: string }>>();

vi.mock("../../api", () => ({
  api: {
    listPrinters: () => listPrinters(),
    setPrinters: (printers: PrinterConfig[]) => setPrinters(printers),
    setPrinterSecret: (id: string, secret: string) => setPrinterSecret(id, secret),
    clearPrinterSecret: (id: string) => clearPrinterSecret(id),
    testPrinterConnection: (id: string) => testPrinterConnection(id),
  },
}));

afterEach(() => {
  cleanup();
  listPrinters.mockReset();
  setPrinters.mockReset();
  setPrinterSecret.mockReset();
  clearPrinterSecret.mockReset();
  testPrinterConnection.mockReset();
});

function app(overrides: Partial<LibraryModel> = {}) {
  const calls = {
    setPrintersOpen: vi.fn(),
    setError: vi.fn(),
    showToast: vi.fn(),
  };
  const model = {
    printersOpen: true,
    ...calls,
    ...overrides,
  } as unknown as LibraryModel;
  return { model, calls };
}

describe("PrintersDialog", () => {
  it("renders nothing when closed", () => {
    const { model } = app({ printersOpen: false });
    const view = render(<PrintersDialog app={model} />);
    expect(view.container.textContent).toBe("");
  });

  it("lists printers when open", async () => {
    listPrinters.mockResolvedValue([
      {
        ...defaultPrinterConfig("moonraker"),
        id: "p-centauri",
        name: "Centauri",
        host: "10.0.0.2",
        hasSecret: false,
      },
    ]);
    const { model } = app();
    render(<PrintersDialog app={model} />);
    expect(await screen.findByText("Centauri")).toBeTruthy();
  });

  it("adds a Bambu printer row and saves after host is set", async () => {
    listPrinters.mockResolvedValue([]);
    setPrinters.mockImplementation(async (rows) => rows);
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await waitFor(() => expect(listPrinters).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: /Add Bambu A1/i }));
    expect(await screen.findByLabelText(/Host or IP/i)).toBeTruthy();
    fireEvent.change(screen.getByLabelText(/Host or IP/i), { target: { value: "192.168.1.10" } });
    fireEvent.change(screen.getByLabelText(/Serial number/i), { target: { value: "01ABCDEF" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(setPrinters).toHaveBeenCalled());
    const saved = setPrinters.mock.calls.at(-1)?.[0] ?? [];
    expect(saved.some((row) => row.kind === "bambuLan" && row.host === "192.168.1.10")).toBe(true);
    expect(calls.setError).not.toHaveBeenCalled();
  });

  it("runs test connection and shows toast", async () => {
    const row: PrinterListItem = {
      ...defaultPrinterConfig("moonraker"),
      id: "p1",
      name: "MK",
      host: "10.0.0.3",
      hasSecret: true,
    };
    listPrinters.mockResolvedValue([row]);
    setPrinters.mockImplementation(async (rows) => rows);
    testPrinterConnection.mockResolvedValue({ ok: true, message: "TCP port 7125 is reachable." });
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await screen.findByText("MK");
    fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
    await waitFor(() => expect(testPrinterConnection).toHaveBeenCalledWith("p1"));
    expect(calls.showToast).toHaveBeenCalledWith("TCP port 7125 is reachable.");
  });

  it("validatePrinterDraft guards Bambu serial when host is set", () => {
    const printer = defaultPrinterConfig("bambuLan");
    printer.host = "1.2.3.4";
    expect(validatePrinterDraft(printer)).toMatch(/serial/i);
    printer.serial = "01ABCDEF";
    expect(validatePrinterDraft(printer)).toBeNull();
  });

  it("saves an access code through the secret command and never echoes it", async () => {
    const row: PrinterListItem = {
      ...defaultPrinterConfig("bambuLan"),
      id: "p-a1",
      name: "A1",
      host: "10.0.0.8",
      serial: "ABC123",
      hasSecret: false,
    };
    listPrinters.mockResolvedValue([row]);
    setPrinters.mockImplementation(async (rows) => rows);
    setPrinterSecret.mockResolvedValue(undefined);
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await screen.findByText("A1");
    fireEvent.change(screen.getByLabelText(/Access code or API key/i), {
      target: { value: "placeholder-secret" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(setPrinterSecret).toHaveBeenCalledWith("p-a1", "placeholder-secret"));
    expect(calls.setError).not.toHaveBeenCalled();
    expect(screen.queryByDisplayValue("placeholder-secret")).toBeNull();
  });

  it("removes the selected printer and clears its stored secret", async () => {
    const row: PrinterListItem = {
      ...defaultPrinterConfig("moonraker"),
      id: "p-rm",
      name: "Spare",
      host: "10.0.0.9",
      hasSecret: true,
    };
    listPrinters.mockResolvedValue([row]);
    setPrinters.mockImplementation(async (rows) => rows);
    clearPrinterSecret.mockResolvedValue(undefined);
    const { model } = app();
    render(<PrintersDialog app={model} />);
    await screen.findByText("Spare");
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(setPrinters).toHaveBeenCalledWith([]));
    expect(clearPrinterSecret).toHaveBeenCalledWith("p-rm");
  });

  it("shows the pinned Bambu certificate fingerprint without echoing a secret", async () => {
    const row: PrinterListItem = {
      ...defaultPrinterConfig("bambuLan"),
      id: "p-a1",
      name: "A1",
      host: "10.0.0.8",
      serial: "ABC123",
      certFingerprint: "abc123fingerprint",
      hasSecret: true,
    };
    listPrinters.mockResolvedValue([row]);
    const { model } = app();
    render(<PrintersDialog app={model} />);
    await screen.findByText("A1");
    expect(screen.getByText(/abc123fingerprint/)).toBeTruthy();
    expect(screen.queryByDisplayValue("placeholder-secret")).toBeNull();
  });

  it("shows a validation error when saving a printer without a host", async () => {
    listPrinters.mockResolvedValue([]);
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await waitFor(() => expect(listPrinters).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: /Add Moonraker/i }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(calls.setError).toHaveBeenCalled());
    expect(setPrinters).not.toHaveBeenCalled();
  });

  it("does not test connection when persist validation fails", async () => {
    listPrinters.mockResolvedValue([]);
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await waitFor(() => expect(listPrinters).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: /Add Moonraker/i }));
    fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
    await waitFor(() => expect(calls.setError).toHaveBeenCalled());
    expect(testPrinterConnection).not.toHaveBeenCalled();
  });

  it("saves and tests the selected printer while an incomplete Bambu draft exists", async () => {
    listPrinters.mockResolvedValue([]);
    setPrinters.mockImplementation(async (rows) => rows);
    testPrinterConnection.mockResolvedValue({ ok: true, message: "ok" });
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await waitFor(() => expect(listPrinters).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: /Add Bambu A1/i }));
    fireEvent.click(screen.getByRole("button", { name: /Add Moonraker/i }));
    const hostInput = screen.getAllByLabelText(/Host or IP/i).at(-1)!;
    fireEvent.change(hostInput, { target: { value: "10.0.0.7" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(setPrinters).toHaveBeenCalled());
    const savedRows = setPrinters.mock.calls.at(-1)?.[0] ?? [];
    expect(savedRows).toHaveLength(1);
    expect(savedRows[0]?.host).toBe("10.0.0.7");
    expect(calls.setError).not.toHaveBeenCalled();
    expect(screen.getByText("Bambu Lab A1")).toBeTruthy();
    listPrinters.mockResolvedValue(
      savedRows.map((row) => ({ ...row, hasSecret: false })),
    );
    fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
    await waitFor(() => expect(testPrinterConnection).toHaveBeenCalled());
    expect(screen.getByText("Bambu Lab A1")).toBeTruthy();
    expect(screen.getByText("Centauri Carbon")).toBeTruthy();
  });

  it("removes an unsaved draft without persisting or validation errors", async () => {
    listPrinters.mockResolvedValue([]);
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await waitFor(() => expect(listPrinters).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: /Add Bambu A1/i }));
    fireEvent.click(screen.getByRole("button", { name: /Add Moonraker/i }));
    fireEvent.change(screen.getByLabelText(/Host or IP/i), { target: { value: "10.0.0.7" } });
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByText("Centauri Carbon")).toBeNull());
    expect(setPrinters).not.toHaveBeenCalled();
    expect(calls.setError).not.toHaveBeenCalled();
  });

  it("does not test connection when saving the printer list fails", async () => {
    const row: PrinterListItem = {
      ...defaultPrinterConfig("moonraker"),
      id: "p1",
      name: "MK",
      host: "10.0.0.3",
      hasSecret: true,
    };
    listPrinters.mockResolvedValue([row]);
    setPrinters.mockRejectedValue(new Error("disk full"));
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await screen.findByText("MK");
    fireEvent.change(screen.getByLabelText(/Host or IP/i), { target: { value: "10.0.0.4" } });
    fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
    await waitFor(() => expect(calls.setError).toHaveBeenCalled());
    expect(testPrinterConnection).not.toHaveBeenCalled();
    expect(String(calls.setError.mock.calls.at(-1)?.[0])).not.toMatch(/not in the list/i);
  });

  it("validates before writing a secret when Test connection is clicked", async () => {
    listPrinters.mockResolvedValue([]);
    setPrinterSecret.mockRejectedValue(new Error("That printer is not in the list."));
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await waitFor(() => expect(listPrinters).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: /Add Moonraker/i }));
    fireEvent.change(screen.getByLabelText(/Access code or API key/i), {
      target: { value: "placeholder-secret" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
    await waitFor(() => expect(calls.setError).toHaveBeenCalled());
    expect(setPrinterSecret).not.toHaveBeenCalled();
    expect(testPrinterConnection).not.toHaveBeenCalled();
    expect(String(calls.setError.mock.calls.at(-1)?.[0])).toMatch(/Centauri Carbon/);
    expect(String(calls.setError.mock.calls.at(-1)?.[0])).not.toMatch(/not in the list/i);
  });

  it("removes a saved printer without failing on an incomplete sibling draft", async () => {
    const row: PrinterListItem = {
      ...defaultPrinterConfig("moonraker"),
      id: "p-keep",
      name: "Keep",
      host: "10.0.0.9",
      hasSecret: false,
    };
    listPrinters.mockResolvedValue([row]);
    setPrinters.mockImplementation(async (rows) => rows);
    clearPrinterSecret.mockResolvedValue(undefined);
    const { model, calls } = app();
    render(<PrintersDialog app={model} />);
    await screen.findByText("Keep");
    fireEvent.click(screen.getByRole("button", { name: /Add Bambu A1/i }));
    fireEvent.click(screen.getByRole("option", { name: /Keep/i }));
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(setPrinters).toHaveBeenCalledWith([]));
    expect(calls.setError).not.toHaveBeenCalled();
    expect(screen.getByText("Bambu Lab A1")).toBeTruthy();
  });

  it("normalizes pasted host URLs on save", async () => {
    listPrinters.mockResolvedValue([]);
    setPrinters.mockImplementation(async (rows) => rows);
    const { model } = app();
    render(<PrintersDialog app={model} />);
    await waitFor(() => expect(listPrinters).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: /Add Moonraker/i }));
    fireEvent.change(screen.getByLabelText(/Host or IP/i), {
      target: { value: "http://ecc.carbon2/" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(setPrinters).toHaveBeenCalled());
    const savedRows = setPrinters.mock.calls.at(-1)?.[0] ?? [];
    expect(savedRows[0]?.host).toBe("ecc.carbon2");
  });
});