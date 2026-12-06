import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { GridBackgroundContextMenu } from "./GridBackgroundContextMenu";

vi.mock("../../lib/reloadAppView", () => ({
  reloadAppView: vi.fn(),
}));

import { reloadAppView } from "../../lib/reloadAppView";

afterEach(() => cleanup());

describe("GridBackgroundContextMenu", () => {
  it("reloads the webview on Refresh", () => {
    const onClose = vi.fn();
    render(
      <GridBackgroundContextMenu menu={{ x: 8, y: 9 }} onClose={onClose} onRescan={() => undefined} />,
    );
    fireEvent.click(screen.getByRole("menuitem", { name: "Refresh (Ctrl+R)" }));
    expect(reloadAppView).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("runs rescan then closes", () => {
    const onClose = vi.fn();
    const onRescan = vi.fn();
    render(
      <GridBackgroundContextMenu menu={{ x: 8, y: 9 }} onClose={onClose} onRescan={onRescan} />,
    );
    fireEvent.click(screen.getByRole("menuitem", { name: "Rescan" }));
    expect(onRescan).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("closes on Escape, outside pointer, and scroll, and stays open for a click inside", () => {
    const onClose = vi.fn();
    render(
      <GridBackgroundContextMenu menu={{ x: 0, y: 0 }} onClose={onClose} onRescan={() => undefined} />,
    );
    fireEvent.pointerDown(screen.getByRole("menuitem", { name: "Rescan" }));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
    onClose.mockClear();
    fireEvent.pointerDown(document.body);
    expect(onClose).toHaveBeenCalledTimes(1);
    onClose.mockClear();
    fireEvent.scroll(document);
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});