import { api } from "../api";
import type { ListDownloadsResult } from "../types";

export function downloadDeleteLabels(paths: string[]): { title: string; success: string } {
  if (paths.length === 1) {
    const base = paths[0].replace(/^.*[/\\]/, "") || paths[0];
    return { title: `Deleting "${base}"...`, success: `Deleted "${base}"` };
  }
  return { title: `Deleting ${paths.length} files...`, success: `Deleted ${paths.length} files` };
}

export function downloadsSelectionAfterRefresh(
  selection: string[],
  list: ListDownloadsResult,
): string[] {
  if (list.status !== "ok") return selection;
  const listed = new Set(list.rows.map((row) => row.absolutePath));
  return selection.filter((path) => listed.has(path));
}

type RunDisk = (opts: {
  title: string;
  cancellable: boolean;
  success: string;
  cancelled: string;
  run: () => Promise<{ cancelled: boolean }>;
  after?: () => Promise<void> | void;
}) => Promise<void>;

export function runDownloadsRecycle(opts: {
  paths: string[];
  runDiskOp: RunDisk;
  refreshDownloads: () => Promise<ListDownloadsResult>;
  setDownloadsSelected: (value: string[] | ((previous: string[]) => string[])) => void;
  setError: (message: string) => void;
}): void {
  if (opts.paths.length === 0) return;
  const { title, success } = downloadDeleteLabels(opts.paths);
  void opts.runDiskOp({
    title,
    cancellable: true,
    success,
    cancelled: "Delete cancelled",
    run: async () => {
      const outcome = await api.recycleDownloadPaths([...opts.paths]);
      if (!outcome.cancelled && outcome.failed.length > 0) {
        opts.setError(outcome.failed.join("\n"));
      }
      return outcome;
    },
    after: async () => {
      const list = await opts.refreshDownloads();
      opts.setDownloadsSelected((previous) => downloadsSelectionAfterRefresh(previous, list));
    },
  });
}
