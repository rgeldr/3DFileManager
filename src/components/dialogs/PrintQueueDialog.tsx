import { useEffect, useState } from "react";
import { api } from "../../api";
import type { LibraryModel } from "../../hooks/useLibrary";
import { printStatusLabel } from "../../lib/printStatus";
import type { PrintQueueBoard, PrintQueueCard } from "../../types";
import { Modal } from "./Modal";

const QUEUE_COLUMNS = ["want", "queued", "printing", "printed", "failed"] as const;

const EMPTY_BOARD: PrintQueueBoard = {
  want: [],
  queued: [],
  printing: [],
  printed: [],
  failed: [],
};

export function PrintQueueDialog({ app }: { app: LibraryModel }) {
  const { printQueueOpen, setPrintQueueOpen, setError, refreshLists, thumbNonce } = app;
  const [board, setBoard] = useState<PrintQueueBoard>(EMPTY_BOARD);

  const reload = async () => {
    const next = await api.getPrintQueueBoard();
    setBoard(next);
  };

  useEffect(() => {
    if (!printQueueOpen) return;
    let cancelled = false;
    void api
      .getPrintQueueBoard()
      .then((next) => {
        if (!cancelled) setBoard(next);
      })
      .catch((err: unknown) => {
        if (!cancelled) setError(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [printQueueOpen, setError, thumbNonce]);

  if (!printQueueOpen) return null;

  const moveCard = async (fileId: number, status: string) => {
    try {
      await api.setPrintStatus(fileId, status);
      await reload();
      await refreshLists();
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <Modal>
      <div className="card print-queue-dialog">
        <div className="row">
          <h2>Print queue</h2>
          <button type="button" onClick={() => setPrintQueueOpen(false)}>
            Close
          </button>
        </div>
        <div className="print-queue-board">
          {QUEUE_COLUMNS.map((status) => (
            <div
              key={status}
              className={`print-queue-column print-queue-${status}`}
              role="group"
              aria-label={printStatusLabel(status)}
              onDragOver={(event) => event.preventDefault()}
              onDrop={(event) => {
                event.preventDefault();
                const fileId = Number(event.dataTransfer.getData("text/plain"));
                if (!Number.isFinite(fileId) || fileId <= 0) return;
                void moveCard(fileId, status);
              }}
            >
              <h3>{printStatusLabel(status)}</h3>
              {board[status].map((card) => (
                <QueueCard key={card.id} card={card} onStartPrint={() => void moveCard(card.id, "printing")} />
              ))}
            </div>
          ))}
        </div>
      </div>
    </Modal>
  );
}

function QueueCard({ card, onStartPrint }: { card: PrintQueueCard; onStartPrint: () => void }) {
  const canStart = card.printStatus === "want" || card.printStatus === "queued";
  return (
    <div
      className="print-queue-card"
      draggable
      onDragStart={(event) => event.dataTransfer.setData("text/plain", String(card.id))}
    >
      <span>{card.sortName}</span>
      {canStart ? (
        <button type="button" aria-label={`Start print ${card.sortName}`} onClick={onStartPrint}>
          Start print
        </button>
      ) : null}
    </div>
  );
}
