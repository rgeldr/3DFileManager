import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { LanShareDialog } from "./LanShareDialog";
import type { LibraryModel } from "../../hooks/useLibrary";

vi.mock("../../api", () => ({
  api: {
    getLanShareStatus: vi.fn().mockResolvedValue({
      enabled: true,
      port: 17341,
      running: true,
      error: null,
      addresses: [{ host: "192.168.1.5", port: 17341, kind: "Ethernet" }],
      pendingPair: {
        requestId: "pair-1",
        clientName: "CLIENT-PC",
        clientAddress: "192.168.1.9",
      },
    }),
    listLanClients: vi.fn().mockResolvedValue([]),
  },
}));

describe("LanShareDialog", () => {
  it("shows pending client name and address for Allow", async () => {
    render(
      <LanShareDialog
        app={{
          lanShareOpen: true,
          setLanShareOpen: () => undefined,
          setError: () => undefined,
          setSettings: () => undefined,
        } as unknown as LibraryModel}
      />,
    );
    expect(await screen.findByText(/CLIENT-PC/)).toBeTruthy();
    expect(screen.getByText(/192.168.1.9/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Allow" })).toBeTruthy();
  });
});