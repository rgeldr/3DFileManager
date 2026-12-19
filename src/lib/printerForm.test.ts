import { describe, expect, it } from "vitest";
import { defaultPrinterConfig, printerKindLabel, validatePrinterDraft } from "./printerForm";

describe("printerForm", () => {
  it("labels printer kinds", () => {
    expect(printerKindLabel("bambuLan")).toMatch(/Bambu/);
    expect(printerKindLabel("moonraker")).toMatch(/Moonraker/);
  });

  it("requires a name and host", () => {
    const printer = defaultPrinterConfig("moonraker");
    expect(validatePrinterDraft(printer)).toMatch(/name/i);
    printer.name = "X";
    expect(validatePrinterDraft(printer)).toMatch(/host/i);
  });
  it("requires Bambu serial numbers", () => {
    const printer = defaultPrinterConfig("bambuLan");
    printer.host = "192.168.1.5";
    expect(validatePrinterDraft(printer)).toMatch(/serial/i);
    printer.serial = "01ABCDEF";
    printer.host = "192.168.1.5";
    expect(validatePrinterDraft(printer)).toBeNull();
  });

  it("Moonraker only needs host and name", () => {
    const printer = defaultPrinterConfig("moonraker");
    printer.name = "Carbon";
    printer.host = "192.168.1.6";
    expect(validatePrinterDraft(printer)).toBeNull();
  });
});