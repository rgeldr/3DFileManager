import { printBadgeText, printBadgeVisible } from "../lib/printStatus";

export function PrintStatusBadge({
  status,
  count,
}: {
  status: string;
  count: number;
}) {
  if (!printBadgeVisible(status, count)) return null;
  return (
    <span className={`print-status-badge print-status-${status}`} data-print-status={status}>
      {printBadgeText(status, count)}
    </span>
  );
}
