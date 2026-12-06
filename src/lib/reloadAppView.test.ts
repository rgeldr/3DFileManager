import { describe, expect, it, vi } from "vitest";
import { reloadAppView } from "./reloadAppView";

describe("reloadAppView", () => {
  it("reloads the window location", () => {
    const reload = vi.fn();
    const previous = window.location;
    Object.defineProperty(window, "location", {
      configurable: true,
      value: { ...previous, reload },
    });
    reloadAppView();
    expect(reload).toHaveBeenCalledTimes(1);
    Object.defineProperty(window, "location", { configurable: true, value: previous });
  });
});