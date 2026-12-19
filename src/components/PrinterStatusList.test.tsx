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
});
