import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DownloadsContextMenu } from "./DownloadsContextMenu";

const revealPathMock = vi.fn(async (_path: string) => undefined);
const recycleDownloadPaths = vi.fn();

vi.mock("../../api", () => ({
  api: {
    revealPath: (path: string) => revealPathMock(path),
    recycleDownloadPaths: (...args: unknown[]) => recycleDownloadPaths(...args),
  },
}));

afterEach(() => {
  cleanup();
  revealPathMock.mockClear();
});

describe("DownloadsContextMenu", () => {
  it("opens Add to library for the current selection", () => {
    const openAddToLibrary = vi.fn();
    const app = { setError: vi.fn(), openAddToLibrary } as never;
    render(
      <DownloadsContextMenu
        app={app}
        menu={{ x: 10, y: 20, path: "C:\\Users\\me\\Downloads\\part.stl", selection: ["a.stl", "b.zip"] }}
        onClose={() => undefined}
      />,
    );
    fireEvent.click(screen.getByRole("menuitem", { name: "Add to library" }));
    expect(openAddToLibrary).toHaveBeenCalledWith(["a.stl", "b.zip"]);
  });

  it("recycles the full selection when Delete is chosen", async () => {
    recycleDownloadPaths.mockResolvedValue({ failed: [], cancelled: false });
    const runDiskOp = vi.fn(async (opts: { run: () => Promise<unknown>; after?: () => Promise<void> }) => {
      await opts.run();
      await opts.after?.();
    });
    const refreshDownloads = vi.fn(async () => ({ status: "ok" as const, truncated: false, rows: [] }));
    const setDownloadsSelected = vi.fn();
    const app = {
      setError: vi.fn(),
      openAddToLibrary: vi.fn(),
      runDiskOp,
      refreshDownloads,
      setDownloadsSelected,
    } as never;
    render(
      <DownloadsContextMenu
        app={app}
        menu={{ x: 1, y: 2, path: "C:\\Users\\me\\Downloads\\b.zip", selection: ["C:\\Users\\me\\Downloads\\a.stl", "C:\\Users\\me\\Downloads\\b.zip"] }}
        onClose={() => undefined}
      />,
    );
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
    await waitFor(() =>
      expect(recycleDownloadPaths).toHaveBeenCalledWith([
        "C:\\Users\\me\\Downloads\\a.stl",
        "C:\\Users\\me\\Downloads\\b.zip",
      ]),
    );
    await waitFor(() => expect(refreshDownloads).toHaveBeenCalled());
  });

  it("shows Rename only for a single selected path", () => {
    const openRenameDownload = vi.fn();
    const app = { setError: vi.fn(), openAddToLibrary: vi.fn(), openRenameDownload } as never;
    const { rerender } = render(
      <DownloadsContextMenu
        app={app}
        menu={{ x: 0, y: 0, path: "C:\\a.stl", selection: ["C:\\a.stl"] }}
        onClose={() => undefined}
      />,
    );
    expect(screen.getByRole("menuitem", { name: "Rename" })).toBeTruthy();
    fireEvent.click(screen.getByRole("menuitem", { name: "Rename" }));
    expect(openRenameDownload).toHaveBeenCalledWith("C:\\a.stl");
    rerender(
      <DownloadsContextMenu
        app={app}
        menu={{ x: 0, y: 0, path: "C:\\a.stl", selection: ["C:\\a.stl", "C:\\b.zip"] }}
        onClose={() => undefined}
      />,
    );
    expect(screen.queryByRole("menuitem", { name: "Rename" })).toBeNull();
  });

  it("reveals the right-clicked path in Explorer", () => {
    const setError = vi.fn();
    const app = { setError } as never;
    render(
      <DownloadsContextMenu
        app={app}
        menu={{ x: 10, y: 20, path: "C:\\Users\\me\\Downloads\\part.stl", selection: ["C:\\Users\\me\\Downloads\\part.stl"] }}
        onClose={() => undefined}
      />,
    );
    fireEvent.click(screen.getByRole("menuitem", { name: "Show in Explorer" }));
    expect(revealPathMock).toHaveBeenCalledWith("C:\\Users\\me\\Downloads\\part.stl");
  });
});
