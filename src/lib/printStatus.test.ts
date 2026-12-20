import { describe, expect, it } from "vitest";
import {
  printBadgeText,
  printBadgeVisible,
  printFilterActive,
  printFilterLabel,
  printStatusLabel,
  isPrintStatus,
} from "./printStatus";

describe("print status labels", () => {
  it("hides the badge for untouched unprinted files and shows Printed ×N", () => {
    expect(printBadgeVisible("unprinted", 0)).toBe(false);
    expect(printBadgeVisible("want", 0)).toBe(true);
    expect(printBadgeVisible("unprinted", 2)).toBe(true);
    expect(printBadgeText("printed", 3)).toBe("Printed ×3");
    expect(printBadgeText("queued", 0)).toBe("Queued");
    expect(printStatusLabel("printing")).toBe("Printing");
    expect(isPrintStatus("queued")).toBe(true);
    expect(isPrintStatus("nope")).toBe(false);
    expect(printFilterLabel("ever-printed")).toBe("Ever printed");
    expect(printFilterActive("all")).toBe(false);
    expect(printFilterActive("want")).toBe(true);
    expect(printStatusLabel("custom")).toBe("custom");
    expect(printFilterLabel("custom")).toBe("custom");
  });
});
