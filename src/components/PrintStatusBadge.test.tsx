import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { PrintStatusBadge } from "./PrintStatusBadge";

afterEach(() => cleanup());

describe("PrintStatusBadge", () => {
  it("hides untouched unprinted files and shows Printed ×N", () => {
    const { rerender } = render(<PrintStatusBadge status="unprinted" count={0} />);
    expect(screen.queryByText(/Printed|Unprinted|Want/)).toBeNull();
    rerender(<PrintStatusBadge status="printed" count={2} />);
    expect(screen.getByText("Printed ×2")).toBeTruthy();
    rerender(<PrintStatusBadge status="queued" count={0} />);
    expect(screen.getByText("Queued")).toBeTruthy();
  });
});
