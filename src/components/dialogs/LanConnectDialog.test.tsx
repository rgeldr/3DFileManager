import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { LanConnectDialog } from "./LanConnectDialog";
import type { LibraryModel } from "../../hooks/useLibrary";

vi.mock("../../api", () => ({
  api: {
    discoverLanHosts: vi.fn().mockResolvedValue([{ name: "HOST-PC", host: "192.168.1.2", port: 17341 }]),
    connectLanLibrary: vi.fn(),
  },
}));

describe("LanConnectDialog", () => {
  it("lists a discovered host and offers manual IPv4", async () => {
    render(
      <LanConnectDialog
        app={{
          lanConnectOpen: true,
          setLanConnectOpen: () => undefined,
          setError: () => undefined,
          reloadTree: async () => [],
          refreshLists: async () => undefined,
          setReady: () => undefined,
          setSettings: () => undefined,
          setFolders: () => undefined,
          setMissingCount: () => undefined,
        } as unknown as LibraryModel}
      />,
    );
    expect(await screen.findByText(/HOST-PC/)).toBeTruthy();
    expect(screen.getByPlaceholderText("192.168.1.10")).toBeTruthy();
    expect(screen.queryByLabelText(/code/i)).toBeNull();
  });
});