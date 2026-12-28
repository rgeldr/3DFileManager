import { api } from "../api";
import type { ListDownloadsResult } from "../types";

export function downloadRenameLabels(path: string, typedName: string): { title: string; success: string } {
  const base = path.replace(/^.*[/\\]/, "") || path;
  const trimmed = typedName.trim();
  return {
    title: `Renaming "${base}"...`,
    success: `Renamed "${trimmed || base}"`,
  };
}

type RunDisk = (opts: {
  title: string;
  cancellable: boolean;
  success: string;
  cancelled: string;
  run: () => Promise<{ cancelled: boolean }>;
  after?: () => Promise<void> | void;
}) => Promise<void>;

export function runDownloadsRename(opts: {
  path: string;
  typedName: string;
  runDiskOp: RunDisk;
  refreshDownloads: () => Promise<ListDownloadsResult>;
  setDownloadsSelected: (value: string[] | ((previous: string[]) => string[])) => void;
  setError: (message: string) => void;
}): void {
  let newPath = opts.path;
  const { title, success } = downloadRenameLabels(opts.path, opts.typedName);
  void opts.runDiskOp({
    title,
    cancellable: false,
    success,
    cancelled: "Rename cancelled",
    run: async () => {
      const outcome = await api.renameDownloadPath(opts.path, opts.typedName);
      newPath = outcome.newPath;
      return outcome;
    },
    after: async () => {
      const list = await opts.refreshDownloads();
      if (list.status !== "ok") {
        opts.setError("Could not refresh the Downloads list.");
        return;
      }
      opts.setDownloadsSelected((previous) =>
        previous.map((item) => (item === opts.path ? newPath : item)),
      );
    },
  });
}