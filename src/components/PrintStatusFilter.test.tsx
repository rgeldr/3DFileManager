import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PrintStatusFilter } from "./PrintStatusFilter";

afterEach(() => cleanup());

describe("PrintStatusFilter", () => {
  it("writes the chosen print filter and closes", () => {
    const onChange = vi.fn();
    render(<PrintStatusFilter value="all" onChange={onChange} />);
    fireEvent.click(screen.getByRole("button", { name: "Print" }));
    fireEvent.click(screen.getByRole("option", { name: "Want" }));
    expect(onChange).toHaveBeenCalledWith("want");
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("closes on Escape", () => {
    render(<PrintStatusFilter value="all" onChange={() => undefined} />);
    fireEvent.click(screen.getByRole("button", { name: "Print" }));
    fireEvent.keyDown(screen.getByRole("dialog", { name: "Filter by print status" }), { key: "Escape" });
    expect(screen.queryByRole("listbox")).toBeNull();
  });
});
