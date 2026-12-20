import { describe, expect, it } from "vitest";
import {
  buildPrintersPersistPayload,
  composePrintersToPersist,
  defaultPrinterConfig,
  normalizePrinterHost,
  printerKindLabel,
  printersUiAfterPersist,
  validatePrinterDraft,
} from "./printerForm";

describe("printerForm", () => {
  it("labels printer kinds", () => {
    expect(printerKindLabel("bambuLan")).toMatch(/Bambu/);
    expect(printerKindLabel("moonraker")).toMatch(/Moonraker/);
  });

  it("validationMessage requires a name and host", () => {
    const printer = defaultPrinterConfig("moonraker");
    printer.name = "";
    expect(validatePrinterDraft(printer)).toBe("Enter a printer name.");
    printer.name = "X";
    expect(validatePrinterDraft(printer)).toMatch(/host/i);
    expect(validatePrinterDraft(printer)).toMatch(/^X:/);
  });

  it("normalizePrinterHost strips URLs and trailing slashes", () => {
    expect(normalizePrinterHost("http://ecc.carbon2/")).toBe("ecc.carbon2");
    expect(normalizePrinterHost("http://192.168.1.127/")).toBe("192.168.1.127");
    expect(normalizePrinterHost("https://192.168.1.127:7125/")).toBe("192.168.1.127:7125");
    expect(normalizePrinterHost("  10.0.0.1  ")).toBe("10.0.0.1");
    expect(normalizePrinterHost("printer.local")).toBe("printer.local");
    expect(normalizePrinterHost("http://[::1]/")).toBe("[::1]");
    expect(normalizePrinterHost("[2001:db8::1]")).toBe("[2001:db8::1]");
    expect(normalizePrinterHost("2001:db8::1")).toBe("2001:db8::1");
    expect(normalizePrinterHost("https://[fe80::1]:7125/server/info")).toBe("[fe80::1]:7125");
  });

  it("buildPrintersPersistPayload ignores incomplete sibling drafts", () => {
    const saved: ReturnType<typeof defaultPrinterConfig>[] = [];
    const incompleteBambu = defaultPrinterConfig("bambuLan");
    const completeMoon = defaultPrinterConfig("moonraker");
    completeMoon.name = "Carbon";
    completeMoon.host = "10.0.0.5";
    const ui = [incompleteBambu, completeMoon];
    const result = buildPrintersPersistPayload(ui, saved, completeMoon.id);
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.toPersist).toHaveLength(1);
    expect(result.toPersist[0]?.id).toBe(completeMoon.id);
  });

  it("composePrintersToPersist normalizes hosts and keeps saved printers", () => {
    const savedMoon = { ...defaultPrinterConfig("moonraker"), id: "saved", name: "Saved", host: "10.0.0.2" };
    const selected = defaultPrinterConfig("moonraker");
    selected.name = "Carbon";
    selected.host = "http://ecc.carbon2/";
    const result = composePrintersToPersist([savedMoon, selected], [savedMoon], selected.id);
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.toPersist.map((row) => row.id).sort()).toEqual(["saved", selected.id].sort());
    expect(result.toPersist.find((row) => row.id === selected.id)?.host).toBe("ecc.carbon2");
  });

  it("composePrintersToPersist reports a missing selected printer", () => {
    const result = composePrintersToPersist([], [], "missing");
    expect(result.ok).toBe(false);
    if (result.ok) return;
    expect(result.error).toMatch(/select a printer/i);
  });

  it("buildPrintersPersistPayload fails on invalid selected printer", () => {
    const moon = defaultPrinterConfig("moonraker");
    moon.name = "Carbon";
    const result = buildPrintersPersistPayload([moon], [], moon.id);
    expect(result.ok).toBe(false);
    if (result.ok) return;
    expect(result.error).toMatch(/Carbon/);
    expect(result.error).toMatch(/host/i);
  });

  it("printersUiAfterPersist keeps incomplete drafts beside stored rows", () => {
    const stored = [{ ...defaultPrinterConfig("moonraker"), name: "Saved", host: "1.1.1.1" }];
    const draft = defaultPrinterConfig("bambuLan");
    const normalizedUi = [stored[0]!, draft];
    const toPersist = [stored[0]!];
    const ui = printersUiAfterPersist(stored, normalizedUi, toPersist);
    expect(ui).toHaveLength(2);
    expect(ui[1]?.id).toBe(draft.id);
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