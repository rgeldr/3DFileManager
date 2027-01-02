import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PrinterStatusList } from "./PrinterStatusList";
import type { PrinterStatusRow } from "../lib/printerStatus";

afterEach(cleanup);

const printing: PrinterStatusRow = {
  id: "p1",
  name: "A1",
  status: "Printing",
  progress: "40%",
  jobName: "benchy",
  remaining: "45 min",
  nozzle: "220 / 220 °C",
  bed: "55 / 55 °C",
  staleLabel: "",
  staleStrong: false,
};

describe("PrinterStatusList", () => {
  it("renders nothing when there are no printers", () => {
    const view = render(<PrinterStatusList rows={[]} selectedId={null} onSelect={() => undefined} />);
    expect(view.container.textContent).toBe("");
  });

  it("shows name, status, and progress while printing", () => {
    render(<PrinterStatusList rows={[printing]} selectedId={null} onSelect={() => undefined} />);
    expect(screen.getByText("Printers")).toBeTruthy();
    expect(screen.getByText("A1")).toBeTruthy();
    expect(screen.getByText("Printing")).toBeTruthy();
    expect(screen.getByText("40%")).toBeTruthy();
  });

  it("omits progress and detail rows when those fields are empty", () => {
    render(
      <PrinterStatusList
        rows={[{ ...printing, progress: "", jobName: "", remaining: "", nozzle: "", bed: "" }]}
        selectedId="p1"
        onSelect={() => undefined}
      />,
    );
    expect(screen.queryByText("40%")).toBeNull();
    expect(screen.queryByText("benchy")).toBeNull();
  });

  it("shows job, remaining time, and temperatures when a printer is selected", () => {
    const onSelect = vi.fn();
    render(<PrinterStatusList rows={[printing]} selectedId="p1" onSelect={onSelect} />);
    expect(screen.getByText("benchy")).toBeTruthy();
    expect(screen.getByText("45 min")).toBeTruthy();
    expect(screen.getByText("Nozzle 220 / 220 °C")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /A1/i }));
    expect(onSelect).toHaveBeenCalledWith("p1");
  });

  it("calls onRefresh from the header button and disables while refreshing", () => {
    const onRefresh = vi.fn();
    const view = render(
      <PrinterStatusList
        rows={[printing]}
        selectedId={null}
        onSelect={() => undefined}
        onRefresh={onRefresh}
        refreshing
      />,
    );
    const button = screen.getByRole("button", { name: /^Refresh$/i });
    expect(button.getAttribute("disabled")).not.toBeNull();
    view.rerender(
      <PrinterStatusList
        rows={[printing]}
        selectedId={null}
        onSelect={() => undefined}
        onRefresh={onRefresh}
        refreshing={false}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: /^Refresh$/i }));
    expect(onRefresh).toHaveBeenCalledTimes(1);
  });

  it("shows a stale label on the row when provided", () => {
    render(
      <PrinterStatusList
        rows={[{ ...printing, staleLabel: "updated 2m ago", staleStrong: true }]}
        selectedId={null}
        onSelect={() => undefined}
      />,
    );
    expect(screen.getByText("updated 2m ago")).toBeTruthy();
  });
});
