import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LibraryModel } from "../../hooks/useLibrary";
import type { McpStatus } from "../../types";
import { api } from "../../api";
import { McpServerDialog, buildMcpClipboardText } from "./McpServerDialog";

const getMcpStatus = vi.fn<() => Promise<McpStatus>>();
const setMcpEnabled = vi.fn<(enabled: boolean) => Promise<McpStatus>>();
const setMcpPort = vi.fn<(port: number) => Promise<McpStatus>>();

vi.mock("../../api", () => ({
  api: {
    getMcpStatus: () => getMcpStatus(),
    setMcpEnabled: (enabled: boolean) => setMcpEnabled(enabled),
    setMcpPort: (port: number) => setMcpPort(port),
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
  afterEach(() => {
    cleanup();
  });

  beforeEach(() => {
    getMcpStatus.mockReset();
    setMcpEnabled.mockReset();
    setMcpPort.mockReset();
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

  it("enables the server and rejects an invalid port", async () => {
    const setError = vi.fn();
    getMcpStatus.mockResolvedValue(sampleStatus());
    setMcpEnabled.mockResolvedValue(sampleStatus({ enabled: true, running: true }));
    render(
      <McpServerDialog
        app={{ mcpOpen: true, setMcpOpen: () => undefined, setError, setSettings: () => undefined } as unknown as LibraryModel}
      />,
    );
    await waitFor(() => {
      expect(screen.getByDisplayValue("17340")).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("checkbox", { name: /Enable MCP server/i }));
    await waitFor(() => {
      expect(setMcpEnabled).toHaveBeenCalledWith(true);
    });
    expect(screen.getByText(/Running on 127.0.0.1:17340/i)).toBeTruthy();
    const port = screen.getByDisplayValue("17340");
    fireEvent.change(port, { target: { value: "0" } });
    fireEvent.blur(port);
    expect(setError).toHaveBeenCalledWith("Port must be an integer between 1 and 65535.");
    expect(api.setMcpPort).toBeDefined();
  });

  it("saves a valid port, shows a bind error, and closes", async () => {
    const setMcpOpen = vi.fn();
    const setSettings = vi.fn();
    getMcpStatus.mockResolvedValue(sampleStatus({ enabled: true, running: false, error: "MCP listen failed" }));
    setMcpPort.mockResolvedValue(sampleStatus({ enabled: true, running: true, port: 17341 }));
    render(
      <McpServerDialog
        app={{ mcpOpen: true, setMcpOpen, setError: () => undefined, setSettings } as unknown as LibraryModel}
      />,
    );
    await waitFor(() => {
      expect(screen.getByText(/Not running \(MCP listen failed\)/i)).toBeTruthy();
    });
    const port = screen.getByDisplayValue("17340");
    fireEvent.change(port, { target: { value: "17341" } });
    fireEvent.blur(port);
    await waitFor(() => {
      expect(setMcpPort).toHaveBeenCalledWith(17341);
    });
    fireEvent.click(screen.getByRole("button", { name: /Close/i }));
    expect(setMcpOpen).toHaveBeenCalledWith(false);
  });

  it("surfaces load, enable, port, and clipboard errors", async () => {
    const setError = vi.fn();
    getMcpStatus.mockRejectedValueOnce("status failed");
    render(
      <McpServerDialog
        app={{ mcpOpen: true, setMcpOpen: () => undefined, setError, setSettings: () => undefined } as unknown as LibraryModel}
      />,
    );
    await waitFor(() => {
      expect(setError).toHaveBeenCalledWith("status failed");
    });
    cleanup();

    getMcpStatus.mockResolvedValue(sampleStatus());
    setMcpEnabled.mockRejectedValueOnce("enable failed");
    setMcpPort.mockRejectedValueOnce("port failed");
    Object.assign(navigator, {
      clipboard: { writeText: vi.fn().mockRejectedValue("copy failed") },
    });
    render(
      <McpServerDialog
        app={{ mcpOpen: true, setMcpOpen: () => undefined, setError, setSettings: () => undefined } as unknown as LibraryModel}
      />,
    );
    await waitFor(() => {
      expect(screen.getByDisplayValue("17340")).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("checkbox", { name: /Enable MCP server/i }));
    await waitFor(() => {
      expect(setError).toHaveBeenCalledWith("enable failed");
    });
    const port = screen.getByDisplayValue("17340");
    fireEvent.change(port, { target: { value: "17341" } });
    fireEvent.blur(port);
    await waitFor(() => {
      expect(setError).toHaveBeenCalledWith("port failed");
    });
    fireEvent.click(screen.getByRole("button", { name: /Copy JSON/i }));
    await waitFor(() => {
      expect(setError).toHaveBeenCalledWith("copy failed");
    });
  });
});
