import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { api } from "../../api";
import type { LibraryModel } from "../../hooks/useLibrary";
import { printStatusLabel } from "../../lib/printStatus";
import {
  isPrintQueueInteractivePointerTarget,
  pointerPastPrintQueueDragSlop,
  queueColumnStatusAtPoint,
} from "../../lib/printQueuePointerDrag";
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

type CardDragSession = {
  cardId: number;
  fromStatus: string;
  label: string;
  pointerId: number;
  originX: number;
  originY: number;
  active: boolean;
};

type DragUi = {
  cardId: number | null;
  hoveredColumn: string | null;
  ghost: { x: number; y: number; label: string } | null;
  active: boolean;
};

const IDLE_DRAG_UI: DragUi = {
  cardId: null,
  hoveredColumn: null,
  ghost: null,
  active: false,
};

export function PrintQueueDialog({ app }: { app: LibraryModel }) {
  const { printQueueOpen, setPrintQueueOpen, setError, refreshLists, thumbNonce } = app;
  const [board, setBoard] = useState<PrintQueueBoard>(EMPTY_BOARD);
  const [dragUi, setDragUi] = useState<DragUi>(IDLE_DRAG_UI);
  const cardDragRef = useRef<CardDragSession | null>(null);

  const reload = async () => {
    const next = await api.getPrintQueueBoard();
    setBoard(next);
  };

  const moveCard = async (fileId: number, status: string) => {
    try {
      await api.setPrintStatus(fileId, status);
      await reload();
      await refreshLists();
    } catch (err) {
      setError(String(err));
    }
  };
  const moveCardRef = useRef(moveCard);
  moveCardRef.current = moveCard;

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

  useEffect(() => {
    if (!printQueueOpen) {
      cardDragRef.current = null;
      setDragUi(IDLE_DRAG_UI);
      return;
    }

    const columnAt = (clientX: number, clientY: number) =>
      queueColumnStatusAtPoint(clientX, clientY, document.elementFromPoint.bind(document));

    const resetDragUi = () => setDragUi(IDLE_DRAG_UI);

    const onMove = (event: PointerEvent) => {
      const drag = cardDragRef.current;
      if (!drag || event.pointerId !== drag.pointerId) return;
      if (!drag.active) {
        if (!pointerPastPrintQueueDragSlop(drag.originX, drag.originY, event.clientX, event.clientY)) return;
        drag.active = true;
      }
      setDragUi({
        cardId: drag.cardId,
        hoveredColumn: columnAt(event.clientX, event.clientY),
        ghost: { x: event.clientX, y: event.clientY, label: drag.label },
        active: true,
      });
    };

    const finish = (event: PointerEvent, commit: boolean) => {
      const drag = cardDragRef.current;
      if (!drag || event.pointerId !== drag.pointerId) return;
      cardDragRef.current = null;
      const wasActive = drag.active;
      const targetStatus = columnAt(event.clientX, event.clientY);
      resetDragUi();
      if (!wasActive || !commit) return;
      if (!targetStatus || targetStatus === drag.fromStatus) return;
      void moveCardRef.current(drag.cardId, targetStatus);
    };

    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      const drag = cardDragRef.current;
      if (!drag?.active) return;
      cardDragRef.current = null;
      resetDragUi();
    };

    const onUp = (event: PointerEvent) => finish(event, true);
    const onCancel = (event: PointerEvent) => finish(event, false);

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("keydown", onKey);
      cardDragRef.current = null;
      setDragUi(IDLE_DRAG_UI);
    };
  }, [printQueueOpen]);

  if (!printQueueOpen) return null;

  const onCardPointerDown = (card: PrintQueueCard) => (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    if (isPrintQueueInteractivePointerTarget(event.target)) return;
    event.preventDefault();
    cardDragRef.current = {
      cardId: card.id,
      fromStatus: card.printStatus,
      label: card.sortName,
      pointerId: event.pointerId,
      originX: event.clientX,
      originY: event.clientY,
      active: false,
    };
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
        <div className={`print-queue-board${dragUi.active ? " is-pointer-dragging" : ""}`}>
          {QUEUE_COLUMNS.map((status) => (
            <div
              key={status}
              data-queue-column={status}
              className={`print-queue-column print-queue-${status}${dragUi.hoveredColumn === status ? " is-drop-target" : ""}`}
              role="group"
              aria-label={printStatusLabel(status)}
            >
              <h3>{printStatusLabel(status)}</h3>
              {board[status].map((card) => (
                <QueueCard
                  key={card.id}
                  card={card}
                  isDragging={dragUi.active && dragUi.cardId === card.id}
                  onPointerDown={onCardPointerDown(card)}
                  onStartPrint={() => void moveCard(card.id, "printing")}
                  onRemove={() => void moveCard(card.id, "unprinted")}
                />
              ))}
            </div>
          ))}
        </div>
        {dragUi.ghost ? (
          <div
            className="print-queue-drag-ghost"
            style={{ left: dragUi.ghost.x, top: dragUi.ghost.y }}
            aria-hidden
          >
            {dragUi.ghost.label}
          </div>
        ) : null}
      </div>
    </Modal>
  );
}

function QueueCard({
  card,
  isDragging,
  onPointerDown,
  onStartPrint,
  onRemove,
}: {
  card: PrintQueueCard;
  isDragging: boolean;
  onPointerDown: (event: ReactPointerEvent<HTMLDivElement>) => void;
  onStartPrint: () => void;
  onRemove: () => void;
}) {
  const canStart = card.printStatus === "want" || card.printStatus === "queued";
  return (
    <div
      className={`print-queue-card${isDragging ? " is-dragging" : ""}`}
      draggable={false}
      onDragStart={(event) => event.preventDefault()}
      onPointerDown={onPointerDown}
    >
      <div className="print-queue-card-header">
        <span className="print-queue-card-title">{card.sortName}</span>
        <button
          type="button"
          className="print-queue-card-remove"
          aria-label={`Remove ${card.sortName} from board`}
          title="Remove from board"
          onClick={onRemove}
        >
          ×
        </button>
      </div>
      {canStart ? (
        <button type="button" aria-label={`Start print ${card.sortName}`} onClick={onStartPrint}>
          Start print
        </button>
      ) : null}
    </div>
  );
}