export const PRINT_STATUSES = ["unprinted", "want", "queued", "printing", "printed", "failed"] as const;
export type PrintStatus = (typeof PRINT_STATUSES)[number];

export const PRINT_FILTERS = [
  "all",
  ...PRINT_STATUSES,
  "ever-printed",
  "never-printed",
] as const;
export type PrintFilter = (typeof PRINT_FILTERS)[number];

const STATUS_LABELS: Record<PrintStatus, string> = {
  unprinted: "Unprinted",
  want: "Want",
  queued: "Queued",
  printing: "Printing",
  printed: "Printed",
  failed: "Failed",
};

const FILTER_LABELS: Record<PrintFilter, string> = {
  all: "All prints",
  ...STATUS_LABELS,
  "ever-printed": "Ever printed",
  "never-printed": "Never printed",
};

export function isPrintStatus(value: string): value is PrintStatus {
  return (PRINT_STATUSES as readonly string[]).includes(value);
}

export function printStatusLabel(status: string): string {
  return isPrintStatus(status) ? STATUS_LABELS[status] : status;
}

export function printFilterLabel(filter: string): string {
  return (PRINT_FILTERS as readonly string[]).includes(filter)
    ? FILTER_LABELS[filter as PrintFilter]
    : filter;
}

export function printFilterActive(filter: string): boolean {
  return filter !== "" && filter !== "all";
}

export function printBadgeVisible(status: string, count: number): boolean {
  return !(status === "unprinted" && count <= 0);
}

export function printBadgeText(status: string, count: number): string {
  if (status === "printed" && count > 0) return `Printed ×${count}`;
  return printStatusLabel(status);
}
