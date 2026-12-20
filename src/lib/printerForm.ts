import type { PrinterConfig, PrinterKind } from "../types";

export function defaultPrinterConfig(kind: PrinterKind): PrinterConfig {
  return {
    id: crypto.randomUUID(),
    name: kind === "bambuLan" ? "Bambu Lab A1" : "Centauri Carbon",
    kind,
    host: "",
    mqttPort: 8883,
    ftpsPort: 990,
    moonrakerPort: 7125,
    serial: "",
    certFingerprint: "",
    enabled: true,
    profileNotes: "",
  };
}

export function normalizePrinterHost(raw: string): string {
  let host = raw.trim();
  host = host.replace(/^https?:\/\//i, "");
  const slash = host.indexOf("/");
  if (slash >= 0) {
    host = host.slice(0, slash);
  }
  return host.replace(/\/+$/, "");
}

function withNormalizedHost(printer: PrinterConfig): PrinterConfig {
  return { ...printer, host: normalizePrinterHost(printer.host) };
}

function validationMessage(printer: PrinterConfig): string | null {
  if (!printer.name.trim()) return "Enter a printer name.";
  if (!normalizePrinterHost(printer.host)) {
    return "Enter the printer IP address or hostname.";
  }
  if (printer.kind === "bambuLan" && !printer.serial.trim()) {
    return "Enter the Bambu serial number exactly as shown on the printer.";
  }
  return null;
}

export function validatePrinterDraft(printer: PrinterConfig): string | null {
  const message = validationMessage(printer);
  if (!message) return null;
  const label = printer.name.trim();
  return label ? `${label}: ${message}` : message;
}

export type PrintersPersistBuildResult =
  | { ok: true; toPersist: PrinterConfig[]; normalizedUi: PrinterConfig[] }
  | { ok: false; error: string };

export function buildPrintersPersistPayload(
  ui: PrinterConfig[],
  saved: PrinterConfig[],
  selectedId: string,
): PrintersPersistBuildResult {
  return composePrintersToPersist(ui, saved, selectedId);
}

export function composePrintersToPersist(
  ui: PrinterConfig[],
  saved: PrinterConfig[],
  requireValidSelectedId?: string,
): PrintersPersistBuildResult {
  const normalizedUi = ui.map(withNormalizedHost);

  if (requireValidSelectedId) {
    const selected = normalizedUi.find((p) => p.id === requireValidSelectedId);
    if (!selected) {
      return { ok: false, error: "Select a printer to save." };
    }
    const selectedErr = validatePrinterDraft(selected);
    if (selectedErr) {
      return { ok: false, error: selectedErr };
    }
  }

  const savedIds = new Set(saved.map((p) => p.id));
  const toPersist: PrinterConfig[] = [];

  for (const savedPrinter of saved) {
    const fromUi = normalizedUi.find((p) => p.id === savedPrinter.id);
    const candidate = fromUi ?? savedPrinter;
    const err = validatePrinterDraft(candidate);
    if (err) {
      return { ok: false, error: err };
    }
    toPersist.push(candidate);
  }

  for (const printer of normalizedUi) {
    if (savedIds.has(printer.id)) continue;
    if (validatePrinterDraft(printer)) continue;
    toPersist.push(printer);
  }

  return { ok: true, toPersist, normalizedUi };
}

export function printersUiAfterPersist(
  stored: PrinterConfig[],
  normalizedUi: PrinterConfig[],
  toPersist: PrinterConfig[],
): PrinterConfig[] {
  const persistedIds = new Set(toPersist.map((p) => p.id));
  const drafts = normalizedUi.filter((p) => !persistedIds.has(p.id));
  return [...stored, ...drafts];
}

export function printerKindLabel(kind: PrinterKind): string {
  return kind === "bambuLan" ? "Bambu Lab (LAN MQTT)" : "Klipper / Moonraker";
}