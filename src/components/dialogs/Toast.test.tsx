import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { LibraryModel } from "../../hooks/useLibrary";
import { Toast } from "./Toast";

afterEach(cleanup);

describe("Toast", () => {
  it("renders a status message when present", () => {
    const { container, rerender } = render(
      <Toast app={{ toast: null } as unknown as LibraryModel} />,
    );
    expect(container.textContent).toBe("");
    rerender(<Toast app={{ toast: "Saved" } as unknown as LibraryModel} />);
    expect(screen.getByRole("status").textContent).toBe("Saved");
  });

  it("dismisses when the toast is clicked", () => {
    const setToast = vi.fn();
    render(
      <Toast
        app={{ toast: "Moonraker is reachable.", setToast } as unknown as LibraryModel}
      />,
    );
    fireEvent.click(screen.getByRole("status"));
    expect(setToast).toHaveBeenCalledWith(null);
  });

  it("dismisses when Enter is pressed on the toast", () => {
    const setToast = vi.fn();
    render(
      <Toast
        app={{ toast: "Moonraker is reachable.", setToast } as unknown as LibraryModel}
      />,
    );
    fireEvent.keyDown(screen.getByRole("status"), { key: "Enter" });
    expect(setToast).toHaveBeenCalledWith(null);
  });
});
