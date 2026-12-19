import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LibraryModel } from "../../hooks/useLibrary";
import type { McpStatus } from "../../types";
import { McpServerDialog, buildMcpClipboardText } from "./McpServerDialog";

const getMcpStatus = vi.fn<() => Promise<McpStatus>>();

vi.mock("../../api", () => ({
  api: {
    getMcpStatus: () => getMcpStatus(),
    setMcpEnabled: vi.fn(),
    setMcpPort: vi.fn(),
  },
}));

function sampleStatus(overrides: Partial<McpStatus> = {}): McpStatus {
  return {
    enabled: false,
    port: 17340,
    running: false,
    error: null,
    clientConfigJson: JSON.stringify(
      { mcpServers: { "3d-file-library": { url: "http://127.0.0.1:17340/mcp" } } },
      null,
      2,
    ),
    ...overrides,
  };
}

function app(open: boolean): LibraryModel {
  return {
    mcpOpen: open,
    setMcpOpen: () => undefined,
    setError: () => undefined,
    setSettings: () => undefined,
  } as unknown as LibraryModel;
}

describe("buildMcpClipboardText", () => {
  it("returns the client config json", () => {
    const status = sampleStatus();
    expect(buildMcpClipboardText(status)).toBe(status.clientConfigJson);
    expect(status.clientConfigJson).toContain("3d-file-library");
    expect(status.clientConfigJson).toContain("127.0.0.1:17340");
  });
});

describe("McpServerDialog", () => {
  beforeEach(() => {
    getMcpStatus.mockReset();
    Object.assign(navigator, {
      clipboard: { writeText: vi.fn().mockResolvedValue(undefined) },
    });
  });

  it("loads off state and copy payload matches status", async () => {
    getMcpStatus.mockResolvedValue(sampleStatus());
    render(<McpServerDialog app={app(true)} />);
    await waitFor(() => {
      expect(screen.getByDisplayValue("17340")).toBeTruthy();
    });
    expect(screen.getByText(/Off/i)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Copy JSON/i }));
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith(sampleStatus().clientConfigJson);
  });
});
