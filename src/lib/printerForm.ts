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

export function validatePrinterDraft(printer: PrinterConfig): string | null {
  if (!printer.name.trim()) return "Enter a printer name.";
  if (!printer.host.trim()) return "Enter the printer IP address or hostname.";
  if (printer.kind === "bambuLan" && !printer.serial.trim()) {
    return "Enter the Bambu serial number exactly as shown on the printer.";
  }
  return null;
}

export function printerKindLabel(kind: PrinterKind): string {
  return kind === "bambuLan" ? "Bambu Lab (LAN MQTT)" : "Klipper / Moonraker";
}