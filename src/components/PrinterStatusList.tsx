import type { PrinterStatusRow } from "../lib/printerStatus";

export function PrinterStatusList({
  rows,
  selectedId,
  onSelect,
  onRefresh,
  refreshing = false,
}: {
  rows: PrinterStatusRow[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onRefresh?: () => void;
  refreshing?: boolean;
}) {
  if (rows.length === 0) return null;
  const selected = rows.find((row) => row.id === selectedId) ?? null;
  return (
    <div className="printer-status">
      <div className="printer-status-header">
        <div className="section-label">Printers</div>
        {onRefresh ? (
          <button
            type="button"
            className="printer-status-refresh"
            disabled={refreshing}
            aria-busy={refreshing}
            onClick={() => void onRefresh()}
          >
            Refresh
          </button>
        ) : null}
      </div>
      <ul className="printer-status-list">
        {rows.map((row) => (
          <li key={row.id}>
            <button
              type="button"
              className={row.id === selectedId ? "selected" : undefined}
              onClick={() => onSelect(row.id)}
            >
              <span className="printer-status-name">{row.name}</span>
              <span className="printer-status-state">{row.status}</span>
              {row.progress ? <span className="printer-status-progress">{row.progress}</span> : null}
            </button>
            {row.staleLabel ? (
              <div
                className={
                  row.staleStrong ? "printer-status-stale printer-status-stale-strong" : "printer-status-stale"
                }
              >
                {row.staleLabel}
              </div>
            ) : null}
          </li>
        ))}
      </ul>
      {selected ? (
        <div className="printer-status-detail">
          {selected.jobName ? <div>{selected.jobName}</div> : null}
          {selected.remaining ? <div>{selected.remaining}</div> : null}
          {selected.nozzle ? <div>Nozzle {selected.nozzle}</div> : null}
          {selected.bed ? <div>Bed {selected.bed}</div> : null}
        </div>
      ) : null}
    </div>
  );
}